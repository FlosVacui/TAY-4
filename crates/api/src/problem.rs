//! Сообщения кодами: `Problem`, каталог MSG, причины и перевод ошибок ядра
//! (ADR-0004, раздел 7). Слов здесь нет: текст выбирает словарь интерфейса.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Позиция схемы: четыре звена, нелинейность и четыре входа.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Position {
    /// Объект.
    W,
    /// Регулятор.
    R,
    /// Главная обратная связь.
    H,
    /// Местная обратная связь.
    G,
    /// Нелинейность.
    N,
    /// Задание.
    #[serde(rename = "f")]
    F,
    /// Возмущение на выходе.
    #[serde(rename = "g")]
    Disturbance,
    /// Воздействие v.
    #[serde(rename = "v")]
    V,
    /// Помеха измерения.
    #[serde(rename = "z")]
    Z,
}

macro_rules! codes {
    ($($name:ident = $text:literal,)*) => {
        /// Номер записи каталога сообщений
        /// (`docs/requirements/fr/output-shell.md`, «Каталог сообщений»).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum MsgCode {
            $(#[doc = $text] #[serde(rename = $text)] $name,)*
        }

        impl MsgCode {
            /// Все коды по возрастанию.
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// Код строкой, как в каталоге.
            #[must_use]
            pub const fn text(self) -> &'static str {
                match self { $(Self::$name => $text,)* }
            }
        }
    };
}

codes! {
    M001 = "MSG-001", M002 = "MSG-002", M003 = "MSG-003", M004 = "MSG-004", M005 = "MSG-005",
    M006 = "MSG-006", M007 = "MSG-007", M008 = "MSG-008", M009 = "MSG-009", M010 = "MSG-010",
    M011 = "MSG-011", M012 = "MSG-012", M013 = "MSG-013", M014 = "MSG-014", M015 = "MSG-015",
    M016 = "MSG-016", M017 = "MSG-017", M018 = "MSG-018", M019 = "MSG-019", M020 = "MSG-020",
    M021 = "MSG-021", M022 = "MSG-022", M023 = "MSG-023", M024 = "MSG-024", M025 = "MSG-025",
    M026 = "MSG-026", M027 = "MSG-027", M028 = "MSG-028", M029 = "MSG-029", M030 = "MSG-030",
    M031 = "MSG-031", M032 = "MSG-032", M033 = "MSG-033", M034 = "MSG-034", M035 = "MSG-035",
    M036 = "MSG-036", M037 = "MSG-037", M038 = "MSG-038", M039 = "MSG-039", M040 = "MSG-040",
    M041 = "MSG-041", M042 = "MSG-042", M043 = "MSG-043", M044 = "MSG-044", M045 = "MSG-045",
    M046 = "MSG-046", M047 = "MSG-047", M048 = "MSG-048", M049 = "MSG-049", M050 = "MSG-050",
    M051 = "MSG-051", M052 = "MSG-052", M053 = "MSG-053", M054 = "MSG-054", M055 = "MSG-055",
    M056 = "MSG-056", M057 = "MSG-057", M058 = "MSG-058", M059 = "MSG-059", M060 = "MSG-060",
    M061 = "MSG-061", M062 = "MSG-062", M063 = "MSG-063", M064 = "MSG-064", M065 = "MSG-065",
    M066 = "MSG-066", M067 = "MSG-067", M068 = "MSG-068", M069 = "MSG-069", M070 = "MSG-070",
    M071 = "MSG-071", M072 = "MSG-072", M073 = "MSG-073", M074 = "MSG-074",
}

macro_rules! reasons {
    ($($(#[$doc:meta])* $name:ident = $text:literal,)*) => {
        /// Уточнение к сообщению: почему отказ или почему значения нет.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS))]
        pub enum ReasonCode {
            $($(#[$doc])* #[serde(rename = $text)] $name,)*
        }

        impl ReasonCode {
            /// Все причины: по списку сверяются словари обоих языков.
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// Причина строкой.
            #[must_use]
            pub const fn text(self) -> &'static str {
                match self { $(Self::$name => $text,)* }
            }
        }
    };
}

reasons! {
    /// Значение больше предела f64.
    Overflow = "overflow",
    /// Коэффициенты вне диапазона точного счёта (М-B-040).
    CoefficientRange = "coefficientRange",
    /// Деление на ноль.
    DivisionByZero = "divisionByZero",
    /// На входе не число.
    NotANumber = "notANumber",
    /// Степень многочлена больше предела.
    DegreeTooHigh = "degreeTooHigh",
    /// Порядок дроби Паде вне ряда 2, 4, 6, 8, 10.
    PadeOrder = "padeOrder",
    /// Шаг не положителен.
    BadStep = "badStep",
    /// Размах оси неразличим рядом с её значениями.
    AxisTooNarrow = "axisTooNarrow",
    /// Аргумент вне области определения.
    OutOfDomain = "outOfDomain",
    /// Знак в этом месте недопустим.
    UnexpectedChar = "unexpectedChar",
    /// Запись оборвана: дальше нужен ещё хотя бы один знак.
    Incomplete = "incomplete",
    /// Буква здесь недопустима.
    LetterNotAllowed = "letterNotAllowed",
    /// Нужно число больше нуля.
    NotPositive = "notPositive",
    /// Отрицательное значение недопустимо.
    Negative = "negative",
    /// Нужно целое число.
    NotInteger = "notInteger",
    /// Значение вне пределов поля.
    OutOfRange = "outOfRange",
    /// «До» меньше «от».
    EmptyRange = "emptyRange",
    /// Перехода |W| = 1 нет.
    NoGainCrossover = "noGainCrossover",
    /// Фаза не доходит до −180°.
    NoPhaseCrossover = "noPhaseCrossover",
    /// Резонанса нет.
    NoResonance = "noResonance",
    /// Процесс не вошёл в полосу до конца окна.
    NotSettled = "notSettled",
    /// Система неустойчива: установившегося значения нет.
    Unstable = "unstable",
    /// Перерегулирования нет: процесс не переходит установившееся значение.
    NoOvershoot = "noOvershoot",
    /// На этом отрезке граница устойчивости не найдена.
    NoCriticalValue = "noCriticalValue",
    /// Значение не определено для этой системы.
    NotDefined = "notDefined",
    /// Полюс точно на этой частоте.
    Pole = "pole",
    /// Модуль равен нулю, фазы нет.
    ZeroModulus = "zeroModulus",
    /// Итерации не сошлись.
    NoConvergence = "noConvergence",
    /// Система при этих значениях не собирается.
    NotAssembled = "notAssembled",
    /// Предел числа шагов.
    StepLimit = "stepLimit",
    /// Предел памяти на историю запаздывания.
    MemoryLimit = "memoryLimit",
    /// Не достигнута точность шага.
    StepAccuracy = "stepAccuracy",
    /// Слишком частые переключения: момент не найти или их не различить.
    TooManySwitches = "tooManySwitches",
    /// Переключений больше предела на окно.
    SwitchLimit = "switchLimit",
    /// Скользящий режим: у закона N нет гистерезиса, переключения идут на одном
    /// пороге, а время стоит. Процесс можно посчитать в режиме 1.1.
    SlidingMode = "slidingMode",
    /// Неустойчивость шага РК4.
    UnstableStep = "unstableStep",
    /// Запаздывание заменено дробью Паде.
    PadeUsed = "padeUsed",
    /// Счёт прерван пользователем.
    Interrupted = "interrupted",
    /// Расчётный процесс остановился.
    CoreStopped = "coreStopped",
    /// Расчётный процесс останавливался три раза за минуту.
    CoreDisabled = "coreDisabled",
    /// Расчётный процесс не ответил за отведённое время.
    StartTimeout = "startTimeout",
    /// Ядро собрано не с этой программой.
    ContractMismatch = "contractMismatch",
    /// Этот расчёт ещё не подключён: он появится на этапе 5.
    NotReady = "notReady",
    /// Запрос не разобран: ошибка программы.
    BadRequest = "badRequest",
    /// Файл не прочитан или не записан.
    FileError = "fileError",
    /// Звено или вариант защищены от правки.
    Locked = "locked",
    /// Правка относится к прежнему типу звена.
    TypeChanged = "typeChanged",
    /// Формула пуста.
    FormulaEmpty = "formulaEmpty",
    /// Формула длиннее 400 знаков.
    FormulaTooLong = "formulaTooLong",
    /// Недопустимый знак в формуле.
    FormulaBadCharacter = "formulaBadCharacter",
    /// Лишняя закрывающая скобка.
    FormulaExtraParenthesis = "formulaExtraParenthesis",
    /// Скобка не закрыта.
    FormulaUnclosedParenthesis = "formulaUnclosedParenthesis",
    /// Нет знака действия перед числом.
    FormulaMissingOperator = "formulaMissingOperator",
    /// Нет выражения.
    FormulaMissingExpression = "formulaMissingExpression",
    /// Имя не p, A, B или exp.
    FormulaUnknownName = "formulaUnknownName",
    /// Неверная запись числа.
    FormulaBadNumber = "formulaBadNumber",
    /// Показатель степени — не целое от нуля.
    FormulaBadExponent = "formulaBadExponent",
    /// Показатель степени больше 1000.
    FormulaExponentTooLarge = "formulaExponentTooLarge",
    /// Степень степени без скобок.
    FormulaPowerOfPower = "formulaPowerOfPower",
    /// После exp нет скобки.
    FormulaExpWithoutParenthesis = "formulaExpWithoutParenthesis",
    /// Скобки вложены глубже 64.
    FormulaTooDeep = "formulaTooDeep",
    /// Деление на нуль в формуле.
    FormulaDivisionByZero = "formulaDivisionByZero",
    /// Число в формуле слишком велико.
    FormulaNumberTooLarge = "formulaNumberTooLarge",
    /// Произведение чисел формулы ниже диапазона точного счёта.
    FormulaNumberTooSmall = "formulaNumberTooSmall",
    /// Степень формулы больше предела порядка.
    FormulaDegreeTooHigh = "formulaDegreeTooHigh",
    /// Промежуточная степень больше 240.
    FormulaIntermediateDegree = "formulaIntermediateDegree",
    /// Степень больше предела вместе с дробью Паде.
    FormulaPadeDegree = "formulaPadeDegree",
    /// Аргумент exp не приводится к −a·p.
    FormulaBadExpArgument = "formulaBadExpArgument",
    /// exp внутри exp.
    FormulaNestedExp = "formulaNestedExp",
    /// Итоговое запаздывание отрицательно.
    FormulaNegativeDelay = "formulaNegativeDelay",
    /// У слагаемых разные запаздывания.
    FormulaDelayMismatch = "formulaDelayMismatch",
    /// D ≡ 0 (М-B-034).
    LoopZeroCharacteristic = "loopZeroCharacteristic",
    /// 1 + K = 0, но D не нулевой.
    LoopDegenerate = "loopDegenerate",
    /// 1 + K = 0 в сборке для процесса.
    LoopDegenerateLinks = "loopDegenerateLinks",
    /// Мгновенная петля через N.
    LoopNonlinear = "loopNonlinear",
    /// Близость корней к мнимой оси не определена: нет корней или их точности.
    AxisUnresolved = "axisUnresolved",
    /// Узлов, где D ≡ 0.
    NodesZeroCharacteristic = "nodesZeroCharacteristic",
    /// Узлов, где 1 + K = 0, а D не нулевой.
    NodesDegenerateLoop = "nodesDegenerateLoop",
    /// Раус и Гурвиц расходятся в пределах округления: система на границе.
    HurwitzRounding = "hurwitzRounding",
    /// Числа η ещё нет: его даёт поиск корней.
    EtaUnavailable = "etaUnavailable",
    /// Сколько узлов сетки и сколько из них устойчивых.
    PartitionNodes = "partitionNodes",
    /// D-разбиение по одной букве: на участке граница возможна, но не определена.
    BoundaryUnresolvedAt = "boundaryUnresolvedAt",
    /// Клетки, где граница есть, но не построена.
    CellsUnresolved = "cellsUnresolved",
    /// Линия рвётся: полюс на оси частот.
    CurvePole = "curvePole",
    /// Линия рвётся: модуль равен нулю.
    CurveZero = "curveZero",
    /// На участке частот значение не определено.
    CurveUndetermined = "curveUndetermined",
    /// На участке частот значение больше предела f64.
    CurveOverflow = "curveOverflow",
    /// Фаза на участке частот недостоверна.
    PhaseDoubtful = "phaseDoubtful",
    /// Модуль на участке частот недостоверен.
    ModulusDoubtful = "modulusDoubtful",
    /// Остальные участки — только числом.
    MoreRuns = "moreRuns",
    /// Кривая показана не до конца: оборотов слишком много.
    CurveCut = "curveCut",
    /// Отметки нет: на этой частоте нет значения.
    MarkSkipped = "markSkipped",
    /// Фаза меняется быстрее, чем идут точки сетки.
    PhaseTooFast = "phaseTooFast",
    /// Сетка редка для фазы: запаздывание слишком велико.
    GridTooCoarse = "gridTooCoarse",
    /// Показана часть фазы: вся кривая — масштабом.
    PhaseClipped = "phaseClipped",
    /// Событие есть, но лежит за окном частот.
    EventOutside = "eventOutside",
    /// Максимумы S и T найдены до предела поиска, дальше не доказаны.
    PeakSearchLimited = "peakSearchLimited",
    /// Чем фаза Николса отличается от ЛФЧХ.
    UnwrappedPhase = "unwrappedPhase",
    /// Поиск частот неполный: участок не разрешён.
    SearchIncomplete = "searchIncomplete",
    /// Участок в поиск не вошёл: значения там недостоверны.
    SearchUntrusted = "searchUntrusted",
    /// Условие выполнено на целом участке частот.
    SearchInterval = "searchInterval",
    /// |W| < 1 на всём диапазоне.
    BelowUnity = "belowUnity",
    /// |W| > 1 на всём диапазоне.
    AboveUnity = "aboveUnity",
    /// Уровень −180° проходится только скачком.
    OnlyInJump = "onlyInJump",
    /// Все точки диапазона недостоверны.
    Untrusted = "untrusted",
    /// Модуль на нулевой частоте равен нулю.
    ZeroAtOrigin = "zeroAtOrigin",
    /// Полюс в нуле: предела нет.
    PoleAtOrigin = "poleAtOrigin",
    /// Полюс на оси частот: наибольшего модуля нет.
    Unbounded = "unbounded",
    /// Максимум — на краю диапазона.
    PeakAtEdge = "peakAtEdge",
    /// Падения ниже порога в диапазоне нет.
    NoBandwidth = "noBandwidth",
    /// Глобальность максимума не доказана: оценки по нему нет.
    PeakNotProven = "peakNotProven",
    /// Корни не разделены: их точность неизвестна.
    RootsNotSeparated = "rootsNotSeparated",
    /// Корней с меткой «?».
    RootsDoubtful = "rootsDoubtful",
    /// Корней нет: многочлен нулевой степени.
    NoRootsAtAll = "noRootsAtAll",
    /// Полюсы разомкнутой системы: сколько и где.
    MapPoles = "mapPoles",
    /// Нули разомкнутой системы.
    MapZeros = "mapZeros",
    /// Корни замкнутой системы.
    MapRoots = "mapRoots",
    /// Колебаний нет: μ = 0, и у затухания за период нет периода.
    NoOscillation = "noOscillation",
    /// Слева от мнимой оси корней нет.
    NoLeftRoots = "noLeftRoots",
    /// Число определяет корень с меткой «?».
    RootDoubtful = "rootDoubtful",
    /// Замкнутая система устойчива.
    SystemStable = "systemStable",
    /// Замкнутая система неустойчива: правых корней.
    SystemUnstable = "systemUnstable",
    /// Замкнутая система на границе устойчивости: корней на оси.
    SystemOnBorder = "systemOnBorder",
    /// Корни пересекают мнимую ось: значение, частота, направление, что дальше.
    AxisCrossed = "axisCrossed",
    /// Корни касаются мнимой оси и возвращаются.
    AxisTouched = "axisTouched",
    /// Корень стоит на мнимой оси.
    AxisHeld = "axisHeld",
    /// Остальные события — только числом.
    MoreEvents = "moreEvents",
    /// Граница устойчивости — на краю диапазона.
    CriticalAtEdge = "criticalAtEdge",
    /// Пересечение возможно, но не определено.
    CriticalUnresolved = "criticalUnresolved",
    /// То же с границами участка.
    CriticalUnresolvedAt = "criticalUnresolvedAt",
    /// Поиск минимума: N включена, время регулирования не задано.
    SettlingRequired = "settlingRequired",
    /// Поиск минимума: шаг счёта не из меню 1.1.
    SearchStep = "searchStep",
    /// Сколько вариантов посчитано.
    VariantsCounted = "variantsCounted",
    /// Последний завершённый вариант прерванного поиска.
    SearchStoppedAt = "searchStoppedAt",
    /// Сколько вариантов пропущено и почему.
    VariantsSkipped = "variantsSkipped",
    /// Пропуск: корень у порога устойчивости.
    SkipOnThreshold = "skipOnThreshold",
    /// Пропуск: корни не посчитаны.
    SkipNoRoots = "skipNoRoots",
    /// Пропуск: значение буквы вне диапазона чисел.
    SkipOutOfRange = "skipOutOfRange",
    /// Пропуск: мгновенная петля через N.
    SkipNonlinearLoop = "skipNonlinearLoop",
    /// Пропуск: запаздывание G меньше разрешения шага.
    SkipDelayBelowStep = "skipDelayBelowStep",
    /// Пропуск: предел шагов.
    SkipStepLimit = "skipStepLimit",
    /// Пропуск: предел памяти истории.
    SkipMemory = "skipMemory",
    /// Пропуск: точность шага не достигнута.
    SkipStepAccuracy = "skipStepAccuracy",
    /// Пропуск: предел переключений.
    SkipSwitches = "skipSwitches",
    /// Пропуск: переключения не различить.
    SkipEvent = "skipEvent",
    /// Пропуск: скользящий режим.
    SkipSliding = "skipSliding",
    /// Пропуск: шаг РК4 неустойчив.
    SkipUnstableStep = "skipUnstableStep",
    /// Пропуск: процесс вышел за диапазон чисел.
    SkipOverflow = "skipOverflow",
    /// Пропуск по другой причине.
    SkipOther = "skipOther",
    /// Лучшие — только среди посчитанных.
    OnlyAmongCounted = "onlyAmongCounted",
    /// Скользящий режим считает режим 1.1.
    SearchTryCompat = "searchTryCompat",
    /// Общий отрезок интегралов и вариант, который его задал.
    CommonHorizon = "commonHorizon",
    /// Общий отрезок упёрся в предел 50 с.
    LongestHorizon = "longestHorizon",
    /// Режим 1.1: у каждого варианта свой отрезок (Q-033).
    OwnHorizons = "ownHorizons",
    /// Лучший вариант — на краю диапазона.
    BestAtEdge = "bestAtEdge",
    /// Второй вариант не хуже в пределах ошибки счёта.
    BestIsClose = "bestIsClose",
    /// Кривая лучшего варианта разошлась со вторым расчётом.
    BestSensitive = "bestSensitive",
    /// Кривую лучшего варианта проверить удалось не до конца.
    BestUnchecked = "bestUnchecked",
    /// Кривая варианта, выбранного по номеру, разошлась со вторым расчётом.
    VariantSensitive = "variantSensitive",
    /// Кривую варианта, выбранного по номеру, проверить удалось не до конца.
    VariantUnchecked = "variantUnchecked",
    /// У скольких вариантов шаг РК4 не проверен.
    VariantsStepUnchecked = "variantsStepUnchecked",
    /// У скольких вариантов импульс короче шага РК4.
    VariantsShortPulse = "variantsShortPulse",
    /// У скольких вариантов точность y ограничена округлением.
    VariantsRounding = "variantsRounding",
    /// Кривых меньше, чем вариантов.
    CurvesShown = "curvesShown",
    /// Варианта с таким номером нет.
    NoSuchVariant = "noSuchVariant",
    /// Показанный вариант и его оценки.
    VariantShown = "variantShown",
    /// Выбранный вариант неустойчив: кривой нет.
    VariantUnstable = "variantUnstable",
    /// Выбранный вариант не посчитан: кривой нет.
    VariantUncounted = "variantUncounted",
    /// Корень ушёл через бесконечность: старший коэффициент обратился в ноль.
    RootEscapes = "rootEscapes",
    /// То же, потому что прямая петля вырождена: 1 + R·G = 0.
    LoopEscapes = "loopEscapes",
    /// Нулевое значение внутри шага: схема там не собирается, и что делают корни рядом,
    /// не определено.
    ZeroNotAssembled = "zeroNotAssembled",
    /// Шаг A велик для запаздывания: часть пересечений могла остаться незамеченной.
    StepTooCoarse = "stepTooCoarse",
    /// События искались не по всем узлам: по скольким из скольких.
    SearchThinned = "searchThinned",
    /// Смен числа правых корней больше, чем поиск успевает разобрать.
    SearchTooCostly = "searchTooCostly",
    /// Незатухающая пара не сходит с оси: границы устойчивости нет.
    UndampedPair = "undampedPair",
    /// То же с границами участка.
    UndampedAt = "undampedAt",
    /// Решение растёт без предела.
    ProcessOverflow = "processOverflow",
    /// Окно процесса ограничено 50 с.
    WindowLimited = "windowLimited",
    /// Корни не разделены: длительность окна — запасная, 10 с.
    WindowGuessed = "windowGuessed",
    /// Шаг РК4 не проверен: корни не найдены.
    StepUnchecked = "stepUnchecked",
    /// Импульс короче шага РК4: его площадь не сохраняется.
    ShortPulse = "shortPulse",
    /// Второй, более точный расчёт с кривой разошёлся: с какого момента и на сколько.
    CurveSensitive = "curveSensitive",
    /// Проверить кривую вторым расчётом удалось не до конца.
    CurveUnchecked = "curveUnchecked",
    /// Показателя нет: он зависит от части кривой, которая не гарантирована.
    CurveUnreliable = "curveUnreliable",
    /// Черновик: пока ползунок движется, кривая не проверена.
    CurveDraft = "curveDraft",
    /// Точность y ограничена вычитанием больших воздействий.
    CurveRounding = "curveRounding",
    /// Процесс не установился: значение — по посчитанному окну.
    ByWindow = "byWindow",
    /// Хвост кривой не установился: среднее и дрейф.
    TailUnsettled = "tailUnsettled",
    /// Среднее хвоста расходится с точным пределом.
    TailDeviates = "tailDeviates",
    /// Установившееся значение близко к нулю: нормировать не на что.
    NearZeroSteady = "nearZeroSteady",
    /// Кривая не дошла до 90 % установившегося значения.
    LevelNotReached = "levelNotReached",
    /// Наибольшее значение — на краю окна: вершина ещё впереди.
    MaximumAtEdge = "maximumAtEdge",
    /// Задание стремится к нулю: ошибку не с чем сравнить.
    ZeroReference = "zeroReference",
    /// Воздействие не приходит к постоянному значению.
    NoInputLimit = "noInputLimit",
    /// Установившихся колебаний в окне нет.
    NoCycle = "noCycle",
    /// Воздействие переменное: колебания вынужденные.
    CycleForced = "cycleForced",
    /// Колебания повторяются через несколько размахов.
    CycleRepeats = "cycleRepeats",
    /// Колебания не прекратятся: предела у процесса нет.
    CycleLasts = "cycleLasts",
    /// Режим 1.1: размах гуляет из-за шага счёта.
    CycleJitters = "cycleJitters",
    /// Полных периодов меньше трёх.
    CycleTooFew = "cycleTooFew",
    /// Колебания ещё не установились.
    CycleChanging = "cycleChanging",
    /// Нелинейность в колебаниях не участвует: размах задали начальные условия.
    CycleLinear = "cycleLinear",
    /// Потерь в контуре нет: размах задали условия, а не схема.
    CycleLossless = "cycleLossless",
    /// Система на границе устойчивости: точного предела нет.
    OnBoundary = "onBoundary",
    /// Обратная связь не единичная: ε — отличие y от f.
    FeedbackNotUnit = "feedbackNotUnit",
    /// N включена: w — производная отклика, а не импульсная характеристика.
    WeightNonlinear = "weightNonlinear",
    /// Наибольшего N(a) внутри оси нет.
    GainPeakAtEdge = "gainPeakAtEdge",
    /// Тип N — 1.
    HarmonicNotIncluded = "harmonicNotIncluded",
    /// У закона нет первой гармоники.
    HarmonicUndefined = "harmonicUndefined",
    /// Закон несимметричен: метод неприменим.
    HarmonicShifted = "harmonicShifted",
    /// C или D в звене: процесс считает другую схему.
    HarmonicOtherScheme = "harmonicOtherScheme",
    /// Метод считает при f = 0, процесс — на своём окне.
    HarmonicZeroInput = "harmonicZeroInput",
    /// Автоколебаний нет: доказано.
    CyclesAbsent = "cyclesAbsent",
    /// Не найдены, но отсутствие не доказано.
    CyclesUndetermined = "cyclesUndetermined",
    /// Список решений может быть неполным.
    CyclesPartly = "cyclesPartly",
    /// Проверены не все частоты.
    CyclesChecked = "cyclesChecked",
    /// Кривые касаются в пределах ошибки счёта.
    CyclesTouch = "cyclesTouch",
    /// Решение неотличимо от порога срабатывания.
    CyclesAtThreshold = "cyclesAtThreshold",
    /// Решения заполняют линию.
    CyclesContinuum = "cyclesContinuum",
    /// Поиск остановлен: слишком долго.
    CyclesBudget = "cyclesBudget",
    /// Показаны первые решения.
    CyclesMany = "cyclesMany",
    /// У линейной части правые полюсы.
    CycleUnstablePlant = "cycleUnstablePlant",
    /// Есть и другая растущая составляющая.
    CycleOtherMode = "cycleOtherMode",
    /// Амплитуда устойчивости не меняет.
    CycleNoChange = "cycleNoChange",
    /// Правые корни не сосчитать.
    CycleNoCount = "cycleNoCount",
    /// Рядом другое решение или порог.
    CycleCrowded = "cycleCrowded",
    /// Мера больше порога.
    CycleApproximate = "cycleApproximate",
    /// Мера ничего не подтверждает.
    CycleMeasureUseless = "cycleMeasureUseless",
    /// Снимков уже предел: девятый не закрепляется.
    PinLimit = "pinLimit",
    /// Такой снимок уже есть.
    PinRepeated = "pinRepeated",
    /// Процесс для сравнения считается слишком долго.
    CycleProcessLong = "cycleProcessLong",
    /// Метод ищет колебания вокруг нуля.
    CycleAroundZero = "cycleAroundZero",
    /// Величина метода: у процесса её нет.
    CycleMethodOnly = "cycleMethodOnly",
    /// Разница метода и процесса.
    CycleCompared = "cycleCompared",
    /// Процесс колеблется, а метод решений не нашёл.
    CycleOnlyProcess = "cycleOnlyProcess",
    /// Процесс колеблется, а метод ответа не дал.
    CycleUnresolved = "cycleUnresolved",
    /// Воздействие сдвинуло вход N: у метода и у процесса разные режимы.
    CycleShiftedInput = "cycleShiftedInput",
    /// Метод нашёл устойчивый режим, а процесс к нему не пришёл.
    CycleNotReached = "cycleNotReached",
    /// Буква — параметр N.
    RegionLetterInLaw = "regionLetterInLaw",
    /// Буквы нет в линейной части.
    RegionNoLetter = "regionNoLetter",
    /// Усиление не положительно.
    RegionGainPositive = "regionGainPositive",
    /// Наименьшее усиление с автоколебаниями.
    RegionLeast = "regionLeast",
    /// То же, но ниже «нет» проверено только в точках.
    RegionLeastFound = "regionLeastFound",
    /// Ниже первого участка с автоколебаниями ответа нет.
    RegionLeastUnclear = "regionLeastUnclear",
    /// На участке только неустойчивые решения.
    RegionUnstable = "regionUnstable",
    /// Участок начинается с неустойчивых решений, устойчивые есть дальше.
    RegionUnstableStart = "regionUnstableStart",
    /// На отрезке автоколебаний нет.
    RegionAbsent = "regionAbsent",
    /// Нет в посчитанных точках, а между ними не доказано.
    RegionNotFound = "regionNotFound",
    /// Участок, где метод ответа не даёт, и почему.
    RegionUndetermined = "regionUndetermined",
    /// К какому отрезку относится ответ.
    RegionLimits = "regionLimits",
    /// Метод считает при f = 0.
    RegionZeroInput = "regionZeroInput",
    /// N включена.
    StepNonlinear = "stepNonlinear",
    /// В звене запаздывание.
    StepDelay = "stepDelay",
    /// Дробь не строго правильная.
    StepImproper = "stepImproper",
    /// Скопление полюсов съедает верные цифры.
    StepClosePoles = "stepClosePoles",
    /// Показанная формула расходится с кривой: близкие полюсы записаны одним.
    StepApproximate = "stepApproximate",
    /// От 1 %: формула для показа не годится, верна только кривая.
    StepUnfit = "stepUnfit",
    /// В эти моменты у кривой по корням нет верных цифр.
    StepUndetermined = "stepUndetermined",
    /// По точкам — только процесс.
    PointsOnlyProcess = "pointsOnlyProcess",
    /// У кривой нет ошибки e.
    PointsNoError = "pointsNoError",
    /// На каком интервале времени построен портрет.
    PortraitWindow = "portraitWindow",
    /// Траектория портрета не посчиталась.
    TrackFailed = "trackFailed",
    /// Траектория портрета разошлась со вторым расчётом.
    TrackSensitive = "trackSensitive",
    /// Траекторию портрета проверить удалось не до конца.
    TrackUnchecked = "trackUnchecked",
    /// Что такое K на годографе по K.
    GainMeaning = "gainMeaning",
    /// Файл больше 4 МиБ.
    TooLarge = "too_large",
    /// Не JSON.
    NotJson = "not_json",
    /// Вложенность больше 32.
    TooDeep = "too_deep",
    /// Повтор ключа.
    DuplicateKey = "duplicate_key",
    /// Файл не варианта.
    NotVariant = "not_variant",
    /// Версия не целая.
    VersionNotInteger = "version_not_integer",
    /// Версия новее программы.
    VersionNewer = "version_newer",
    /// v3 с номером меньше 3.
    VersionUnsupported = "version_unsupported",
    /// Негодное название.
    BadTitle = "bad_title",
    /// Негодный порядок.
    BadOrder = "bad_order",
    /// Негодное зерно.
    BadRandomSeed = "bad_random_seed",
    /// letters не объект.
    BadLetters = "bad_letters",
    /// Имя буквы не из ABCD.
    UnknownLetter = "unknown_letter",
    /// Значение буквы не число.
    BadLetterValue = "bad_letter_value",
    /// Нет записей.
    NoRecords = "no_records",
    /// Больше 500 записей.
    TooManyRecords = "too_many_records",
    /// Запись не объект.
    RecordNotObject = "record_not_object",
    /// Строка короче 4 знаков.
    RecordShort = "record_short",
    /// Имя позиции — не один знак.
    RecordBadName = "record_bad_name",
    /// Нет такой позиции.
    RecordBadLetter = "record_bad_letter",
    /// Тип не число.
    RecordTypeNotNumber = "record_type_not_number",
    /// Тип не целое.
    RecordTypeNotInteger = "record_type_not_integer",
    /// Нет такого типа у позиции.
    RecordTypeRange = "record_type_range",
    /// Sel не звёздочка и не пробел.
    RecordBadSel = "record_bad_sel",
    /// selected не логическое.
    RecordBadSelected = "record_bad_selected",
    /// params не массив строк.
    RecordParamsNotStrings = "record_params_not_strings",
    /// Больше 20 параметров.
    RecordTooManyParams = "record_too_many_params",
    /// Параметр длиннее 16 знаков.
    RecordParamLong = "record_param_long",
    /// Параметр не число.
    RecordParamNotNumber = "record_param_not_number",
    /// Формула не строка.
    RecordFormulaNotString = "record_formula_not_string",
    /// Формула длиннее 400 знаков.
    RecordFormulaLong = "record_formula_long",
    /// Формула не у типа 21.
    RecordFormulaExtra = "record_formula_extra",
    /// У позиции нет выбранной записи.
    NotSelected = "not_selected",
    /// У позиции выбрано несколько записей.
    ManySelected = "many_selected",
    /// Неизвестные поля больше 256 КиБ.
    UnknownTooLarge = "unknown_too_large",
    /// `snapshots` не список, или снимков больше 19: лишние не прочитаны.
    BadSnapshots = "bad_snapshots",
    /// Снимок негоден и не прочитан: поле называет место.
    BadSnapshot = "bad_snapshot",
    /// В старом файле выбрано несколько записей позиции.
    SeveralSelected = "several_selected",
    /// Пара «позиция, тип» записана несколько раз.
    RepeatedType = "repeated_type",
    /// Знаки .vrt после позиции 164.
    TailIgnored = "tail_ignored",
    /// Строки .vrt с текстом только после позиции 255.
    LinesIgnored = "lines_ignored",
    /// Последняя строка .vrt обрывается.
    Truncated = "truncated",
    /// Снята метка UTF-8.
    Utf8Bom = "utf8_bom",
    /// Поля JSON CONTROL 2 не читаются.
    FieldsIgnored = "fields_ignored",
    /// Неизвестные поля v3 сохранены.
    UnknownKept = "unknown_kept",
    /// Предупреждений больше, чем показано.
    MoreWarnings = "more_warnings",
    /// Не хранится название.
    LossTitle = "loss_title",
    /// Не хранится порядок блоков.
    LossOrder = "loss_order",
    /// Не хранятся значения букв.
    LossLetters = "loss_letters",
    /// Не хранится зерно.
    LossSeed = "loss_seed",
    /// Не хранятся неизвестные поля.
    LossUnknown = "loss_unknown",
    /// Снимки.
    LossSnapshots = "loss_snapshots",
    /// Снимки, которым не хватило места в файле v3.
    LossSnapshotsLarge = "loss_snapshots_large",
    /// Негодные снимки: вариант пишется без них.
    LossSnapshotsBad = "loss_snapshots_bad",
    /// Типа нет в CONTROL 1.1.
    NoteNewType = "note_new_type",
    /// Записей больше, чем читает CONTROL 1.1.
    NoteManyRecords = "note_many_records",
    /// Прочая ошибка системы; code — её имя.
    IoError = "io_error",
    /// Файл только для чтения.
    FileReadOnly = "file_read_only",
    /// Нет доступа к файлу или папке.
    FileNoAccess = "file_no_access",
    /// Нет места на диске.
    FileNoSpace = "file_no_space",
    /// Файл занят другой программой.
    FileBusy = "file_busy",
    /// Файла или папки нет.
    FileNotFound = "file_not_found",
    /// Это не файл: папка или устройство.
    FileNotRegular = "file_not_regular",
    /// Имя файла длиннее, чем разрешает система.
    FileNameTooLong = "file_name_too_long",
    /// Диск или сетевая папка недоступны.
    FolderUnavailable = "folder_unavailable",
    /// Диск не ответил вовремя: дела с ним не ждут.
    DiskSilent = "disk_silent",
    /// Копия прежнего файла не удалась: запись не шла.
    BackupFailed = "backup_failed",
    /// «Перечитать»: своя правка осталась в файле рядом.
    OwnEditKept = "own_edit_kept",
    /// Черновик не записывается: работа пока только в окне.
    DraftNotKept = "draft_not_kept",
    /// Записано всё, кроме снимков: формат их не хранит.
    SnapshotsNotKept = "snapshots_not_kept",
    /// Записано всё, кроме снимков, которым не хватило места.
    SnapshotsNotFit = "snapshots_not_fit",
    /// Файлов принято не столько, сколько просили.
    FilesSkipped = "files_skipped",
    /// Настройки держит другая запущенная программа.
    SettingsElsewhere = "settings_elsewhere",
    /// Рисунок — в буфере обмена.
    PictureCopied = "pictureCopied",
    /// Буфер обмена не принял рисунок.
    ClipboardFailed = "clipboardFailed",
    /// Легенда рисунка не помещается даже на самый высокий лист.
    LegendTooLong = "legendTooLong",
    /// Готовый файл пишется на диск.
    Saving = "saving",
    /// Точки кривых записаны в файл.
    CurvesSaved = "curvesSaved",
}

/// Подстановка в текст сообщения.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum ArgValue {
    /// Число: порядок, предел, номер.
    Number(f64),
    /// Чужой текст: имя файла, кусок формулы. Выводится только как текст.
    Text(String),
}

/// Важность сообщения.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// Отказ.
    Error,
    /// Результат есть, но с оговоркой.
    Warning,
    /// Для сведения.
    Info,
}

/// Место, где возникла причина: звено, поле, знак.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Place {
    /// Позиция схемы.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    /// Номер типа звена.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<u32>,
    /// Номер параметра звена, с нуля.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<u32>,
    /// Имя поля настроек.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// Номер знака в тексте, с единицы.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub char: Option<u32>,
    /// Строка файла варианта, с единицы.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Знак в этой строке, с единицы.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    /// Поле файла: указатель RFC 6901, `/elements/0/params/1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Узел сетки: при каких A и B отказала сборка.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<Vec<crate::diagram::Subject>>,
}

/// Сообщение без слов: код, причина, место и подстановки.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Problem {
    /// Запись каталога. У отказа поля ввода её нет (М-V-013): есть причина и
    /// место.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub msg: Option<MsgCode>,
    /// Уточнение.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub reason: Option<ReasonCode>,
    /// Где это.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub at: Option<Box<Place>>,
    /// Подстановки.
    #[cfg_attr(feature = "ts", ts(type = "Record<string, ArgValue>"))]
    pub args: BTreeMap<String, ArgValue>,
    /// Важность.
    pub severity: Severity,
}

impl Problem {
    /// Отказ с кодом `msg`.
    #[must_use]
    pub fn new(msg: MsgCode) -> Self {
        Self { msg: Some(msg), ..Self::blank() }
    }

    /// Отказ поля ввода: причина без записи каталога.
    #[must_use]
    pub fn field(reason: ReasonCode) -> Self {
        Self::blank().because(reason)
    }

    fn blank() -> Self {
        Self { msg: None, reason: None, at: None, args: BTreeMap::new(), severity: Severity::Error }
    }

    /// То же с причиной.
    #[must_use]
    pub fn because(mut self, reason: ReasonCode) -> Self {
        self.reason = Some(reason);
        self
    }

    /// То же с местом.
    #[must_use]
    pub fn at(mut self, place: Place) -> Self {
        self.at = Some(Box::new(place));
        self
    }

    /// То же с подстановкой.
    #[must_use]
    pub fn arg(mut self, name: &str, value: ArgValue) -> Self {
        self.args.insert(name.to_owned(), value);
        self
    }

    /// То же с другой важностью.
    #[must_use]
    pub fn severity(mut self, severity: Severity) -> Self {
        self.severity = severity;
        self
    }

    /// Внутренняя ошибка программы (MSG-067).
    #[must_use]
    pub fn internal() -> Self {
        Self::new(MsgCode::M067)
    }

    /// Запрос не разобран: ошибка программы, а не пользователя.
    #[must_use]
    pub fn bad_request() -> Self {
        Self::new(MsgCode::M067).because(ReasonCode::BadRequest)
    }

    /// То же с подстановкой-числом.
    #[must_use]
    pub fn count(self, name: &str, value: usize) -> Self {
        // счётчики программы далеки от 2⁵³
        self.arg(name, ArgValue::Number(value as f64))
    }

    /// То же с подстановкой-текстом.
    #[must_use]
    pub fn text(self, name: &str, value: impl Into<String>) -> Self {
        self.arg(name, ArgValue::Text(value.into()))
    }

    /// Замечание к ответу: причина без записи каталога.
    #[must_use]
    pub fn note(reason: ReasonCode) -> Self {
        Self::field(reason).severity(Severity::Info)
    }

    /// Расчёт ещё не подключён.
    #[must_use]
    pub fn not_ready() -> Self {
        Self::new(MsgCode::M034).because(ReasonCode::NotReady)
    }
}

/// Перевод ошибки ядра в сообщение. Коды `CORE-0xx` наружу не выходят.
///
/// Перечисление ошибок ядра открытое, поэтому полноту таблицы проверяет тест, а
/// незнакомый код становится внутренней ошибкой.
#[must_use]
pub fn from_core(error: tay4_core::Error) -> Problem {
    use tay4_core::Error as E;
    if let Some(reason) = process_reason(error) {
        return Problem::new(MsgCode::M065).because(reason);
    }
    match reason_of(error) {
        Some(reason) => Problem::new(MsgCode::M042).because(reason),
        None if error == E::Cancelled => {
            Problem::new(MsgCode::M034).because(ReasonCode::Interrupted).severity(Severity::Info)
        }
        // D ≡ 0: в CONTROL это своё сообщение, а не «ошибка расчёта» (М-D-003)
        None if error == E::ZeroPolynomial => {
            Problem::new(MsgCode::M011).because(ReasonCode::LoopZeroCharacteristic)
        }
        None if error == E::ZeroChannel => Problem::new(MsgCode::M013),
        None if error == E::DelayTooLong => Problem::new(MsgCode::M014),
        None => Problem::internal(),
    }
}

/// Почему процесс не досчитан (MSG-065). М-F-010, М-F-011, М-F-013, М-F-016.
fn process_reason(error: tay4_core::Error) -> Option<ReasonCode> {
    use tay4_core::Error as E;
    Some(match error {
        E::StepAccuracy => ReasonCode::StepAccuracy,
        E::StepBudget => ReasonCode::StepLimit,
        E::HistoryMemory => ReasonCode::MemoryLimit,
        E::EventFailure => ReasonCode::TooManySwitches,
        E::SwitchBudget => ReasonCode::SwitchLimit,
        E::Sliding => ReasonCode::SlidingMode,
        E::Rk4Unstable => ReasonCode::UnstableStep,
        _ => return None,
    })
}

fn reason_of(error: tay4_core::Error) -> Option<ReasonCode> {
    use tay4_core::Error as E;
    Some(match error {
        E::NotFinite | E::DecimalSyntax => ReasonCode::NotANumber,
        E::RangeLow => ReasonCode::CoefficientRange,
        E::RangeHigh => ReasonCode::Overflow,
        E::DivisionByZero => ReasonCode::DivisionByZero,
        E::PadeOrder => ReasonCode::PadeOrder,
        E::OutOfDomain | E::Delay => ReasonCode::OutOfDomain,
        E::AxisStep => ReasonCode::BadStep,
        E::AxisTooNarrow => ReasonCode::AxisTooNarrow,
        E::DegreeTooHigh | E::RootDegree => ReasonCode::DegreeTooHigh,
        // EmptyPolynomial, LengthMismatch, SplineNodes, TimeGrid — ошибки
        // вызывающего кода, RootCountInvariant — самого ядра
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tay4_core::Error as E;

    #[test]
    fn codes_are_consecutive() {
        assert_eq!(MsgCode::ALL.len(), 74);
        for (i, code) in MsgCode::ALL.iter().enumerate() {
            assert_eq!(code.text(), format!("MSG-{:03}", i + 1));
            assert_eq!(serde_json::to_value(code).unwrap(), code.text());
        }
    }

    /// Каждый код ядра либо переведён, либо назван внутренней ошибкой осознанно.
    #[test]
    fn every_core_error_is_decided() {
        let internal = [
            E::EmptyPolynomial,
            E::LengthMismatch,
            E::SplineNodes,
            E::RootCountInvariant,
            E::TimeGrid,
        ];
        let known = [
            E::NotFinite,
            E::RangeLow,
            E::RangeHigh,
            E::DivisionByZero,
            E::EmptyPolynomial,
            E::LengthMismatch,
            E::PadeOrder,
            E::Delay,
            E::SplineNodes,
            E::OutOfDomain,
            E::AxisStep,
            E::AxisTooNarrow,
            E::DegreeTooHigh,
            E::Cancelled,
            E::DecimalSyntax,
            E::ZeroPolynomial,
            E::RootCountInvariant,
            E::RootDegree,
            E::ZeroChannel,
            E::StepAccuracy,
            E::StepBudget,
            E::HistoryMemory,
            E::EventFailure,
            E::SwitchBudget,
            E::Rk4Unstable,
            E::DelayTooLong,
            E::TimeGrid,
            E::Sliding,
        ];
        // Новый код в crates/core обязан попасть и сюда. Номера идут блоками.
        let decided: Vec<_> = known.iter().map(|e| format!("\"{}\"", e.code())).collect();
        let source = include_str!("../../core/src/error.rs");
        for n in 1..=99 {
            let code = format!("\"CORE-{n:03}\"");
            let known = decided.contains(&code);
            assert_eq!(source.contains(&code), known, "{code}: дополните таблицу");
        }
        for error in known {
            let problem = from_core(error);
            assert_eq!(problem.msg == Some(MsgCode::M067), internal.contains(&error), "{error}");
            let text = serde_json::to_string(&problem).unwrap();
            assert!(!text.contains("CORE"), "код ядра вышел наружу: {text}");
        }
        assert_eq!(from_core(E::ZeroPolynomial).msg, Some(MsgCode::M011));
        assert_eq!(from_core(E::DecimalSyntax).reason, Some(ReasonCode::NotANumber));
        assert_eq!(from_core(E::DelayTooLong).msg, Some(MsgCode::M014));
        assert_eq!(from_core(E::ZeroChannel).msg, Some(MsgCode::M013));
        for (error, reason) in [
            (E::StepAccuracy, ReasonCode::StepAccuracy),
            (E::StepBudget, ReasonCode::StepLimit),
            (E::HistoryMemory, ReasonCode::MemoryLimit),
            (E::EventFailure, ReasonCode::TooManySwitches),
            (E::SwitchBudget, ReasonCode::SwitchLimit),
            (E::Sliding, ReasonCode::SlidingMode),
            (E::Rk4Unstable, ReasonCode::UnstableStep),
        ] {
            let problem = from_core(error);
            assert_eq!((problem.msg, problem.reason), (Some(MsgCode::M065), Some(reason)));
        }
    }
}
