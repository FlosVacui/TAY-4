//! Запрос → модель `tay4-control` и отказы сборки → сообщения (ADR-0004,
//! разделы 2 и 7). Правил расчёта здесь нет.

use tay4_control::formula::{FormulaError, FormulaReason};
use tay4_control::scheme::FORMULA_TYPE;
use tay4_control::{
    BadElement, BlockOrder, BuildError, LetterValues, LoopReason, NumberText, RangeReason, Record,
    Value, Variant,
};
use tay4_core::pade::PadeOrder;

use crate::diagram::Subject;
use crate::problem::{MsgCode, Place, Position, Problem, ReasonCode, from_core};
use crate::request::{self, CalcMode, CalcParams, ElementInput, SystemInput};

impl From<tay4_control::Position> for Position {
    fn from(p: tay4_control::Position) -> Self {
        use tay4_control::Position as P;
        match p {
            P::W => Self::W,
            P::R => Self::R,
            P::H => Self::H,
            P::G => Self::G,
            P::N => Self::N,
            P::InF => Self::F,
            P::InG => Self::Disturbance,
            P::InV => Self::V,
            P::InZ => Self::Z,
        }
    }
}

impl From<Position> for tay4_control::Position {
    fn from(p: Position) -> Self {
        match p {
            Position::W => Self::W,
            Position::R => Self::R,
            Position::H => Self::H,
            Position::G => Self::G,
            Position::N => Self::N,
            Position::F => Self::InF,
            Position::Disturbance => Self::InG,
            Position::V => Self::InV,
            Position::Z => Self::InZ,
        }
    }
}

impl From<request::BlockOrder> for BlockOrder {
    fn from(o: request::BlockOrder) -> Self {
        match o {
            request::BlockOrder::R => Self::RN,
            request::BlockOrder::N => Self::NR,
        }
    }
}

impl From<BlockOrder> for request::BlockOrder {
    fn from(o: BlockOrder) -> Self {
        match o {
            BlockOrder::RN => Self::R,
            BlockOrder::NR => Self::N,
        }
    }
}

/// Запись звена из запроса. Поля проверены при вводе и чтении файла, поэтому
/// негодное значение — ошибка программы.
pub(crate) fn record(e: &ElementInput) -> Result<Record, Problem> {
    let place =
        |param| Place { position: Some(e.position), kind: Some(e.kind), param, ..Place::default() };
    let bad = |param| Problem::bad_request().at(place(param));
    let values = e.params.iter().zip(0..).map(|(t, i)| Value::parse(t).map_err(|_| bad(Some(i))));
    let values = values.collect::<Result<_, _>>()?;
    let kind = u8::try_from(e.kind).map_err(|_| bad(None))?;
    let formula = e.formula.clone().unwrap_or_default();
    Record::new(e.position.into(), kind, true, values, formula).map_err(|_| bad(None))
}

/// Значения букв из запроса.
pub(crate) fn letters(from: &request::Letters) -> Result<tay4_control::Letters, Problem> {
    use tay4_control::Letter as L;
    let mut out = tay4_control::Letters::default();
    for (letter, text) in [(L::A, &from.a), (L::B, &from.b), (L::C, &from.c), (L::D, &from.d)] {
        let Some(text) = text else { continue };
        let value = NumberText::parse(text).map_err(|_| {
            let field = Some(letter.text().to_owned());
            Problem::bad_request().at(Place { field, ..Place::default() })
        })?;
        out.set(letter, value);
    }
    Ok(out)
}

/// Вариант из девяти выбранных звеньев запроса.
pub(crate) fn variant(system: &SystemInput) -> Result<Variant, Problem> {
    let records = system.elements.iter().map(record).collect::<Result<_, _>>()?;
    let mut v = Variant::new(records).map_err(|_| Problem::bad_request())?;
    v.set_order(Some(system.order.into()));
    v.letters = letters(&system.letters)?;
    v.random_seed = Some(system.random_seed);
    Ok(v)
}

/// Порядок Паде, доступный в режиме расчёта. М-B-021, М-B-052.
pub(crate) fn pade(calc: &CalcParams) -> Result<PadeOrder, Problem> {
    let order = PadeOrder::try_from(calc.pade).map_err(from_core)?;
    let mode = match calc.mode {
        CalcMode::Main => tay4_control::Mode::Main,
        CalcMode::Compat11 => tay4_control::Mode::Compat11,
    };
    if mode.pade_orders().contains(&order) {
        Ok(order)
    } else {
        Err(from_core(tay4_core::Error::PadeOrder))
    }
}

/// Числа вместо букв для одного расчёта.
pub(crate) fn values(v: &Variant) -> LetterValues {
    (&v.letters).into()
}

fn place(e: &BadElement) -> Place {
    // параметров не больше 20
    let param = e.param.map(|p| p as u32);
    Place {
        position: Some(e.position.into()),
        kind: Some(e.kind.into()),
        param,
        ..Place::default()
    }
}

/// Причина отказа формулы. М-B-015, FR-SCH-017.
///
/// Перечисление ядра открытое: полноту держит тест, а незнакомая причина — это
/// ошибка программы, и она названа.
pub(crate) fn formula_reason(reason: FormulaReason) -> ReasonCode {
    use FormulaReason as F;
    use ReasonCode as R;
    match reason {
        F::Empty => R::FormulaEmpty,
        F::TooLong => R::FormulaTooLong,
        F::BadCharacter => R::FormulaBadCharacter,
        F::ExtraParenthesis => R::FormulaExtraParenthesis,
        F::UnclosedParenthesis => R::FormulaUnclosedParenthesis,
        F::MissingOperator => R::FormulaMissingOperator,
        F::MissingExpression => R::FormulaMissingExpression,
        F::UnknownName => R::FormulaUnknownName,
        F::BadNumber => R::FormulaBadNumber,
        F::BadExponent => R::FormulaBadExponent,
        F::ExponentTooLarge => R::FormulaExponentTooLarge,
        F::PowerOfPower => R::FormulaPowerOfPower,
        F::ExpWithoutParenthesis => R::FormulaExpWithoutParenthesis,
        F::TooDeep => R::FormulaTooDeep,
        F::DivisionByZero => R::FormulaDivisionByZero,
        F::NumberTooLarge => R::FormulaNumberTooLarge,
        F::NumberTooSmall => R::FormulaNumberTooSmall,
        F::DegreeTooHigh => R::FormulaDegreeTooHigh,
        F::IntermediateDegreeTooHigh => R::FormulaIntermediateDegree,
        F::PadeDegreeTooHigh => R::FormulaPadeDegree,
        F::BadExpArgument => R::FormulaBadExpArgument,
        F::NestedExp => R::FormulaNestedExp,
        F::NegativeDelay => R::FormulaNegativeDelay,
        F::DelayMismatch => R::FormulaDelayMismatch,
        _ => R::BadRequest,
    }
}

/// Номер знака формулы: их не больше 401.
fn char_at(error: &FormulaError) -> Option<u32> {
    error.position.map(|p| p as u32)
}

/// Отказ поля формулы: причина и знак, без записи каталога (М-V-013).
pub(crate) fn formula_field(error: &FormulaError) -> Problem {
    let place = Place { char: char_at(error), ..Place::default() };
    Problem::field(formula_reason(error.reason)).at(place)
}

pub(crate) fn loop_reason(reason: LoopReason) -> ReasonCode {
    match reason {
        LoopReason::ZeroCharacteristic => ReasonCode::LoopZeroCharacteristic,
        LoopReason::DegenerateLoop => ReasonCode::LoopDegenerate,
        LoopReason::DegenerateLoopLinks => ReasonCode::LoopDegenerateLinks,
        LoopReason::NonlinearLoop => ReasonCode::LoopNonlinear,
    }
}

/// Отказ сборки одним сообщением: место — первое неверное звено.
/// `b_scheme.md`, раздел 3.
pub(crate) fn from_build(error: &BuildError) -> Problem {
    let elements = error.elements();
    let at = |p: Problem| match elements.first() {
        Some(e) => p.at(place(e)),
        None => p,
    };
    match error {
        BuildError::BadElements(list) => {
            let blocks: Vec<_> = list.iter().map(|e| e.position.to_string()).collect();
            at(Problem::new(MsgCode::M007).text("blocks", blocks.join(", ")))
        }
        BuildError::DelayInR(_) => at(Problem::new(MsgCode::M008)),
        BuildError::OrderTooHigh { order } => Problem::new(MsgCode::M009)
            .count("order", *order)
            .count("limit", BuildError::order_limit()),
        BuildError::ZeroOrder => Problem::new(MsgCode::M010),
        BuildError::DirectLoop(reason) => Problem::new(MsgCode::M011).because(loop_reason(*reason)),
        BuildError::Formula { link, error } => Problem::new(MsgCode::M012)
            .because(formula_reason(error.reason))
            .at(Place {
                position: Some((*link).into()),
                kind: Some(FORMULA_TYPE.into()),
                char: char_at(error),
                ..Place::default()
            })
            .text("position", link.to_string()),
        BuildError::ZeroNumerator(_) => Problem::new(MsgCode::M013),
        BuildError::Range { reason, .. } => at(Problem::new(MsgCode::M042).because(match reason {
            RangeReason::TooSmall => ReasonCode::CoefficientRange,
            RangeReason::Overflow => ReasonCode::Overflow,
        })),
        // Новый отказ модели обязан получить сообщение: см. тест полноты
        _ => Problem::internal(),
    }
}

/// То же по одному сообщению на звено: значки схемы.
pub(crate) fn each_from_build(error: &BuildError) -> Vec<Problem> {
    match error {
        BuildError::BadElements(list) => {
            list.iter().map(|e| from_build(&BuildError::BadElements(vec![*e]))).collect()
        }
        other => vec![from_build(other)],
    }
}

/// Отказ расчёта на сетке: сборка узла или ядро.
#[derive(Debug)]
pub(crate) enum NodeError {
    /// Система узла не собралась; второе — значения A и B, меняющиеся по сетке.
    Build(BuildError, Vec<Subject>),
    /// Отказ ядра, в том числе отмена.
    Core(tay4_core::Error),
}

impl From<tay4_core::Error> for NodeError {
    fn from(e: tay4_core::Error) -> Self {
        Self::Core(e)
    }
}

impl NodeError {
    pub(crate) fn problem(&self) -> Problem {
        match self {
            Self::Build(e, node) => {
                let p = from_build(e);
                if node.is_empty() {
                    return p;
                }
                let at = p.at.as_deref().cloned().unwrap_or_default();
                p.at(Place { node: Some(node.clone()), ..at })
            }
            Self::Core(e) => from_core(*e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Имена вариантов перечисления `name` в исходнике.
    fn variants(source: &str, name: &str) -> Vec<String> {
        let start = source.find(&format!("pub enum {name} {{")).unwrap();
        let body = &source[start..];
        let body = &body[..body.find("\n}").unwrap()];
        body.lines()
            .filter_map(|l| l.strip_prefix("    "))
            .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
            .map(|l| l.split(['(', '{', ',', ' ']).next().unwrap().to_owned())
            .collect()
    }

    /// Каждая причина формулы переведена: ветвь «прочее» не срабатывает.
    #[test]
    fn every_formula_reason_is_translated() {
        let source = include_str!("../../control/src/formula/mod.rs");
        let own = include_str!("system.rs");
        let names = variants(source, "FormulaReason");
        assert_eq!(names.len(), 24);
        for name in names {
            assert!(own.contains(&format!("F::{name} => R::Formula")), "{name}");
        }
        let error = FormulaError { reason: FormulaReason::PowerOfPower, position: Some(4) };
        let problem = formula_field(&error);
        assert_eq!(problem.reason, Some(ReasonCode::FormulaPowerOfPower));
        assert_eq!((problem.msg, problem.at.unwrap().char), (None, Some(4)));
    }

    /// Каждый отказ сборки — со своим номером, тем же, что у модели.
    #[test]
    fn every_build_error_keeps_its_message() {
        let e = BadElement { position: tay4_control::Position::W, kind: 3, param: Some(1) };
        let formula = tay4_control::Formula::parse("p^2^").unwrap_err();
        let all = [
            BuildError::BadElements(vec![e, BadElement { kind: 1, param: None, ..e }]),
            BuildError::DelayInR(e),
            BuildError::OrderTooHigh { order: 61 },
            BuildError::ZeroOrder,
            BuildError::DirectLoop(LoopReason::NonlinearLoop),
            BuildError::Formula { link: tay4_control::Position::H, error: formula },
            BuildError::ZeroNumerator(tay4_control::Channel::Closed),
            BuildError::Range { link: Some(e), reason: RangeReason::TooSmall },
        ];
        let source = include_str!("../../control/src/error.rs");
        assert_eq!(variants(source, "BuildError").len(), all.len());
        for error in &all {
            let problem = from_build(error);
            assert_eq!(problem.msg.map(MsgCode::text), Some(error.message()));
            let first = error.elements().first().map(|e| Position::from(e.position));
            assert_eq!(problem.at.and_then(|p| p.position), first, "{error}");
        }
        assert_eq!(each_from_build(&all[0]).len(), 2);
        let loops = [
            LoopReason::ZeroCharacteristic,
            LoopReason::DegenerateLoop,
            LoopReason::DegenerateLoopLinks,
            LoopReason::NonlinearLoop,
        ];
        assert_eq!(variants(source, "LoopReason").len(), loops.len());
        let reasons: std::collections::HashSet<_> = loops.map(loop_reason).into();
        assert_eq!(reasons.len(), loops.len());
    }

    #[test]
    fn positions_go_both_ways() {
        for p in tay4_control::Position::ALL {
            let mine = Position::from(p);
            assert_eq!(tay4_control::Position::from(mine), p);
            assert_eq!(serde_json::to_value(mine).unwrap(), p.to_string());
        }
    }
}
