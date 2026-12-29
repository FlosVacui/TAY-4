//! Разбор записи формулы в обратную польскую запись (FR-SCH-015).
//!
//! Грамматика:
//! ```text
//! формула   = слагаемое (('+' | '-') слагаемое)*
//! слагаемое = знаковое (('*' | '/') знаковое | степень)*
//! знаковое  = ('+' | '-')* степень
//! степень   = атом ('^' (целое | '(' целое ')'))?
//! атом      = число | 'p' | 'A' | 'B' | 'exp' '(' формула ')' | '(' формула ')'
//! ```
//! Степень сразу после выражения — умножение с тем же старшинством, что у `*`
//! и `/`: `1/2p` = (1/2)·p.

use super::{FormulaError, FormulaReason, MAX_DEPTH, MAX_FORMULA_LEN, MAX_POWER, Op};
use crate::value::Letter;
use tay4_core::poly::RBig;

type Result<T> = core::result::Result<T, FormulaError>;

fn is_minus(c: char) -> bool {
    matches!(c, '-' | '\u{2212}' | '\u{2013}')
}

fn is_mul(c: char) -> bool {
    matches!(c, '*' | '·' | '×')
}

fn is_div(c: char) -> bool {
    matches!(c, '/' | '÷')
}

fn is_point(c: char) -> bool {
    matches!(c, '.' | ',')
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё')
}

/// Действия и точные значения чисел в порядке записи.
pub(super) fn parse(text: &str) -> Result<(Vec<Op>, Vec<RBig>)> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() > MAX_FORMULA_LEN {
        return Err(FormulaError::whole(FormulaReason::TooLong));
    }
    let mut p = Parser { chars, pos: 0, depth: 0, ops: Vec::new(), numbers: Vec::new() };
    p.skip_spaces();
    if p.peek().is_none() {
        return Err(FormulaError::whole(FormulaReason::Empty));
    }
    p.expression()?;
    match p.peek() {
        None => Ok((p.ops, p.numbers)),
        Some(')') => p.fail(FormulaReason::ExtraParenthesis),
        Some(_) => p.fail(FormulaReason::BadCharacter),
    }
}

struct Parser {
    chars: Vec<char>,
    /// Номер текущего знака с нуля.
    pos: usize,
    depth: usize,
    ops: Vec<Op>,
    numbers: Vec<RBig>,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while self.peek().is_some_and(|c| c <= ' ' || c == '\u{a0}') {
            self.pos += 1;
        }
    }

    /// Следующий значимый знак: пробелы между знаками не важны.
    fn next_significant(&mut self) -> Option<char> {
        self.skip_spaces();
        self.peek()
    }

    /// Место текущего знака с единицы.
    fn place(&self) -> usize {
        self.pos + 1
    }

    fn fail<T>(&self, reason: FormulaReason) -> Result<T> {
        Err(FormulaError::at(reason, self.place()))
    }

    fn expression(&mut self) -> Result<()> {
        self.term()?;
        while let Some(c) = self.next_significant() {
            let place = self.place();
            let op = if c == '+' {
                Op::Add(place)
            } else if is_minus(c) {
                Op::Sub(place)
            } else {
                break;
            };
            self.pos += 1;
            self.term()?;
            self.ops.push(op);
        }
        Ok(())
    }

    fn term(&mut self) -> Result<()> {
        self.signed()?;
        while let Some(c) = self.next_significant() {
            let place = self.place();
            if is_mul(c) || is_div(c) {
                self.pos += 1;
                self.signed()?;
                self.ops.push(if is_mul(c) { Op::Mul(place) } else { Op::Div(place) });
            } else if is_name(c) || c == '(' {
                self.power()?;
                self.ops.push(Op::Mul(place));
            } else if c.is_ascii_digit() || is_point(c) {
                return self.fail(FormulaReason::MissingOperator);
            } else {
                break;
            }
        }
        Ok(())
    }

    fn signed(&mut self) -> Result<()> {
        let mut negative = false;
        while let Some(c) = self.next_significant().filter(|&c| c == '+' || is_minus(c)) {
            negative ^= c != '+';
            self.pos += 1;
        }
        self.power()?;
        if negative {
            self.ops.push(Op::Negate);
        }
        Ok(())
    }

    fn power(&mut self) -> Result<()> {
        self.atom()?;
        if self.next_significant() == Some('^') {
            let place = self.place();
            self.pos += 1;
            let n = self.exponent()?;
            self.ops.push(Op::Pow(n, place));
            if self.next_significant() == Some('^') {
                return self.fail(FormulaReason::PowerOfPower);
            }
        }
        Ok(())
    }

    fn exponent(&mut self) -> Result<u32> {
        let open = (self.next_significant() == Some('(')).then(|| self.place());
        if open.is_some() {
            self.pos += 1;
            self.skip_spaces();
        }
        let start = self.place();
        let mut n = 0_u32;
        while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
            n = n.saturating_mul(10).saturating_add(d);
            self.pos += 1;
        }
        if self.place() == start || self.peek().is_some_and(is_point) {
            return Err(FormulaError::at(FormulaReason::BadExponent, start));
        }
        if n > MAX_POWER {
            return Err(FormulaError::at(FormulaReason::ExponentTooLarge, start));
        }
        if let Some(open) = open {
            match self.next_significant() {
                Some(')') => self.pos += 1,
                None => return Err(FormulaError::at(FormulaReason::UnclosedParenthesis, open)),
                Some(_) => return self.fail(FormulaReason::BadExponent),
            }
        }
        Ok(n)
    }

    /// Выражение в скобках; текущий знак — открывающая скобка.
    fn parentheses(&mut self) -> Result<()> {
        let open = self.place();
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return self.fail(FormulaReason::TooDeep);
        }
        self.pos += 1;
        self.expression()?;
        match self.peek() {
            Some(')') => self.pos += 1,
            None => return Err(FormulaError::at(FormulaReason::UnclosedParenthesis, open)),
            Some(_) => return self.fail(FormulaReason::BadCharacter),
        }
        self.depth -= 1;
        Ok(())
    }

    fn atom(&mut self) -> Result<()> {
        let Some(c) = self.next_significant() else {
            return self.fail(FormulaReason::MissingExpression);
        };
        let place = self.place();
        match c {
            '(' => self.parentheses()?,
            ')' => return self.fail(FormulaReason::MissingExpression),
            'p' | 'P' => self.single(Op::P),
            'A' => self.single(Op::Letter(Letter::A)),
            'B' => self.single(Op::Letter(Letter::B)),
            _ if c.is_ascii_digit() || is_point(c) => self.number()?,
            _ if self.at_exp() => {
                self.pos += 3;
                if self.next_significant() != Some('(') {
                    return self.fail(FormulaReason::ExpWithoutParenthesis);
                }
                self.parentheses()?;
                self.ops.push(Op::Exp(place));
            }
            _ if is_name(c) => return self.fail(FormulaReason::UnknownName),
            // знак действия на месте выражения: `2*`, `*p`, `2+/3`
            _ if is_mul(c) || is_div(c) || c == '^' => {
                return self.fail(FormulaReason::MissingExpression);
            }
            _ => return self.fail(FormulaReason::BadCharacter),
        }
        Ok(())
    }

    fn single(&mut self, op: Op) {
        self.ops.push(op);
        self.pos += 1;
    }

    fn at_exp(&self) -> bool {
        let name = self.chars[self.pos..].iter().take(3);
        name.map(char::to_ascii_lowercase).eq("exp".chars())
    }

    fn digits(&mut self, out: &mut String) {
        while let Some(c) = self.peek().filter(char::is_ascii_digit) {
            out.push(c);
            self.pos += 1;
        }
    }

    fn number(&mut self) -> Result<()> {
        let place = self.place();
        // ведущий ноль нужен записи «.5»
        let mut text = String::from("0");
        self.digits(&mut text);
        if self.peek().is_some_and(is_point) {
            text.push('.');
            self.pos += 1;
            self.digits(&mut text);
        }
        if text == "0." {
            return Err(FormulaError::at(FormulaReason::BadNumber, place));
        }
        // порядок — только если после e идут цифры: в `2exp(-p)` e начинает имя
        if self.peek().is_some_and(|c| c == 'e' || c == 'E') {
            let sign = self.chars.get(self.pos + 1).copied().filter(|&c| c == '+' || c == '-');
            let first = self.pos + 1 + usize::from(sign.is_some());
            if self.chars.get(first).is_some_and(char::is_ascii_digit) {
                text.push('e');
                text.extend(sign);
                self.pos = first;
                self.digits(&mut text);
            }
        }
        match text.parse::<f64>() {
            Ok(x) if x.is_finite() => {
                self.ops.push(Op::Number(x));
                self.numbers.push(if x == 0.0 { RBig::ZERO } else { exact(&text) });
            }
            _ => return Err(FormulaError::at(FormulaReason::NumberTooLarge, place)),
        }
        Ok(())
    }
}

/// Десятичная запись точно. Число в f64 — не ноль и конечно, поэтому порядок
/// ограничен длиной записи.
fn exact(text: &str) -> RBig {
    let (mantissa, exp) = text.split_once('e').unwrap_or((text, "0"));
    let (whole, part) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = whole.bytes().chain(part.bytes());
    let m = digits.fold(RBig::ZERO, |m, c| m * RBig::from(10) + RBig::from(c - b'0'));
    let exp = exp.parse::<isize>().unwrap_or(0) - part.len().cast_signed();
    m * RBig::from(10).pow(exp)
}
