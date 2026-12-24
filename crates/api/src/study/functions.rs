//! Передаточные функции деревом формулы (FR-SCH-026, FR-SCH-027).

use tay4_control::{BuildError, Channel, Opening, Position, link};
use tay4_core::poly::{Bounded, Poly};
use tay4_core::{Dd, Tf};

use super::{Task, done};
use crate::Envelope;
use crate::formula::{MathNode, Term};
use crate::number::{Lang, Unit, Value, format_value};
use crate::problem::{Problem, ReasonCode, Severity};
use crate::reply::{FormulaId, NamedFormula, StudyResult};
use crate::request::OpenAt;
use crate::system::from_build;

/// Значащих цифр у коэффициентов. FR-SCH-027.
const DIGITS: u32 = 6;

impl From<OpenAt> for Opening {
    fn from(open: OpenAt) -> Self {
        match open {
            OpenAt::H => Self::H,
            OpenAt::X => Self::X,
        }
    }
}

fn sym(text: &str) -> MathNode {
    MathNode::Sym { text: text.into() }
}

fn num(text: impl Into<String>) -> MathNode {
    MathNode::Num { text: text.into() }
}

fn power(base: MathNode, exp: MathNode) -> MathNode {
    MathNode::Pow { base: Box::new(base), exp: Box::new(exp) }
}

/// Модуль числа множителями: `1.5·10⁻⁷`.
fn number(x: f64) -> Vec<MathNode> {
    let value = Value::significant(x.abs(), Unit::None, DIGITS);
    let text = format_value(&value, Lang::En).unwrap_or_default().replace('\u{2212}', "-");
    let Some((mantissa, exponent)) = text.split_once('E') else { return vec![num(text)] };
    let ten = power(num("10"), num(exponent));
    if mantissa == "1" { vec![ten] } else { vec![num(mantissa), ten] }
}

fn product(mut items: Vec<MathNode>) -> MathNode {
    match (items.pop(), items.is_empty()) {
        (Some(one), true) => one,
        (Some(last), false) => {
            items.push(last);
            MathNode::Mul { items }
        }
        (None, _) => num("1"),
    }
}

/// Многочлен по убыванию степеней: нулевые коэффициенты опущены, единица при p
/// не пишется.
fn polynomial(p: &Poly<Dd>) -> MathNode {
    let top = p.degree();
    let mut items = Vec::new();
    for (i, c) in p.coeffs().iter().enumerate() {
        let c = c.to_f64();
        if c == 0.0 {
            continue;
        }
        let mut factors = number(c);
        let base = match top - i {
            0 => None,
            1 => Some(sym("p")),
            n => Some(power(sym("p"), num(n.to_string()))),
        };
        if let Some(base) = base {
            if factors == [num("1")] {
                factors.clear();
            }
            factors.push(base);
        }
        items.push(Term { minus: c < 0.0, node: product(factors) });
    }
    match (items.pop(), items.is_empty()) {
        (None, _) => num("0"),
        // Одно слагаемое — не сумма: скобки ему не нужны
        (Some(Term { minus: false, node }), true) => node,
        (Some(last), _) => {
            items.push(last);
            MathNode::Sum { items }
        }
    }
}

fn is_one(p: &Poly<Dd>) -> bool {
    p.degree() == 0 && p.coeffs()[0] == Dd::ONE
}

fn ratio(top: &Poly<Dd>, below: &Poly<Dd>) -> MathNode {
    let above = polynomial(top);
    if is_one(below) || top.is_zero() {
        return above;
    }
    MathNode::Frac { num: Box::new(above), den: Box::new(polynomial(below)) }
}

/// Дробь звена и e^(−τp), если запаздывание есть. Паде здесь нет.
pub(crate) fn link_formula(tf: &Tf) -> MathNode {
    let rational = ratio(tf.num(), tf.den());
    if tf.delay() == 0.0 {
        return rational;
    }
    let mut shift = number(tf.delay());
    if shift == [num("1")] {
        shift.clear();
    }
    shift.push(sym("p"));
    let exp = MathNode::Sum { items: vec![Term { minus: true, node: product(shift) }] };
    let delay = power(sym("e"), exp);
    if is_one(tf.num()) && is_one(tf.den()) {
        return delay;
    }
    MathNode::Mul { items: vec![rational, delay] }
}

fn clean(p: &Bounded) -> Poly<Dd> {
    p.flush_noise().trim().poly().clone()
}

/// W, R, H, G — как есть; Wраз, Φ и D — с дробью Паде вместо запаздывания.
pub(super) fn transfer_functions(
    task: &Task<'_>,
    open: OpenAt,
) -> Result<Envelope<StudyResult>, Problem> {
    let model = task.model()?;
    let mut formulas = Vec::new();
    let mut notes = Vec::new();
    let mut add = |id, node| formulas.push(NamedFormula { id, node });
    let links = [FormulaId::LinkW, FormulaId::LinkR, FormulaId::LinkH, FormulaId::LinkG];
    let mut delayed = false;
    for (id, position) in links.into_iter().zip(Position::LINKS) {
        let view = link::view(&task.variant, position, &task.values);
        // Система собрана, значит, каждое звено есть
        if let Ok(Some(view)) = view {
            delayed |= view.tf.delay() > 0.0;
            add(id, link_formula(&view.tf));
        }
    }
    let channels =
        [(FormulaId::Open, Channel::Open(open.into())), (FormulaId::Closed, Channel::Closed)];
    for (id, channel) in channels {
        match model.reduced(channel) {
            Ok(f) => add(id, ratio(&clean(&f.num), &clean(&f.den))),
            Err(e @ BuildError::ZeroNumerator(_)) => {
                add(id, num("0"));
                notes.push(from_build(&e).severity(Severity::Info));
            }
            Err(e) => return Err(from_build(&e)),
        }
    }
    add(FormulaId::Characteristic, polynomial(&clean(model.characteristic())));
    if delayed {
        let order = model.pade().order() as usize;
        notes.push(Problem::note(ReasonCode::PadeUsed).count("order", order));
    }
    // Одно и то же о двух каналах говорится один раз
    notes.dedup();
    Ok(done(StudyResult { formulas, notes, subject: task.subject(), ..StudyResult::default() }))
}
