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
    M071 = "MSG-071", M072 = "MSG-072",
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
    /// Слишком частые переключения.
    TooManySwitches = "tooManySwitches",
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
    pub at: Option<Place>,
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
        self.at = Some(place);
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
        None if error == E::ZeroPolynomial => Problem::new(MsgCode::M011),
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
        assert_eq!(MsgCode::ALL.len(), 72);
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
            (E::Sliding, ReasonCode::SlidingMode),
            (E::Rk4Unstable, ReasonCode::UnstableStep),
        ] {
            let problem = from_core(error);
            assert_eq!((problem.msg, problem.reason), (Some(MsgCode::M065), Some(reason)));
        }
    }
}
