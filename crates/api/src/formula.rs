//! Дерево формулы и его запись текстом и LaTeX (ADR-0004, раздел 5).

use serde::{Deserialize, Serialize};

use crate::number::{Lang, localize};

/// Узел формулы.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "t", rename_all = "camelCase", deny_unknown_fields)]
pub enum MathNode {
    /// Дробь.
    Frac {
        /// Числитель.
        num: Box<MathNode>,
        /// Знаменатель.
        den: Box<MathNode>,
    },
    /// Степень.
    Pow {
        /// Основание.
        base: Box<MathNode>,
        /// Показатель.
        exp: Box<MathNode>,
    },
    /// Нижний индекс.
    Sub {
        /// Обозначение.
        base: Box<MathNode>,
        /// Индекс.
        index: Box<MathNode>,
    },
    /// Обозначение: латинская или греческая буква, имя функции.
    Sym {
        /// Знаки Юникода: `K`, `τ`, `sin`.
        text: String,
    },
    /// Число текстом с точкой и дефисом; десятичный знак ставит запись.
    Num {
        /// Например, `0.73`.
        text: String,
    },
    /// Произведение.
    Mul {
        /// Множители.
        items: Vec<MathNode>,
    },
    /// Функция: `cos(0.5·t)`.
    Call {
        /// Имя: латинские буквы.
        name: String,
        /// Аргумент.
        arg: Box<MathNode>,
    },
    /// Сумма.
    Sum {
        /// Слагаемые.
        items: Vec<Term>,
    },
}

/// Слагаемое со знаком.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Term {
    /// `true` — вычитается.
    pub minus: bool,
    /// Само слагаемое.
    pub node: MathNode,
}

/// Вид записи.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum FormulaStyle {
    /// Обычный текст в одну строку.
    Text,
    /// LaTeX; эта же строка идёт в KaTeX.
    Latex,
    /// Mathcad (FR-SCH-027). Подключит 5.2.
    Mathcad,
}

/// Предел вложенности: дерево приходит и снаружи.
const MAX_DEPTH: u32 = 64;

/// Записать формулу. `None` — вид ещё не подключён или дерево слишком глубокое.
#[must_use]
pub fn write(node: &MathNode, style: FormulaStyle, lang: Lang) -> Option<String> {
    let mut out = String::new();
    let written = match style {
        FormulaStyle::Text => text(node, lang, MAX_DEPTH, &mut out),
        FormulaStyle::Latex => latex(node, lang, MAX_DEPTH, &mut out),
        FormulaStyle::Mathcad => None,
    };
    written.map(|()| out)
}

fn is_sum(node: &MathNode) -> bool {
    matches!(node, MathNode::Sum { items } if items.len() > 1 || items.first().is_some_and(|t| t.minus))
}

/// Нужны ли скобки основанию степени.
fn is_compound(node: &MathNode) -> bool {
    !matches!(node, MathNode::Sym { .. } | MathNode::Num { .. } | MathNode::Sub { .. })
}

fn bracket(
    wrap: bool,
    (open, close): (&str, &str),
    out: &mut String,
    inner: impl FnOnce(&mut String) -> Option<()>,
) -> Option<()> {
    if wrap {
        out.push_str(open);
    }
    inner(out)?;
    if wrap {
        out.push_str(close);
    }
    Some(())
}

const ROUND: (&str, &str) = ("(", ")");
const LARGE: (&str, &str) = ("\\left(", "\\right)");

fn text(node: &MathNode, lang: Lang, depth: u32, out: &mut String) -> Option<()> {
    let depth = depth.checked_sub(1)?;
    match node {
        MathNode::Frac { num, den } => {
            bracket(is_sum(num), ROUND, out, |o| text(num, lang, depth, o))?;
            out.push('/');
            let wrap = !matches!(**den, MathNode::Sym { .. } | MathNode::Num { .. });
            bracket(wrap, ROUND, out, |o| text(den, lang, depth, o))?;
        }
        MathNode::Pow { base, exp } => {
            bracket(is_compound(base), ROUND, out, |o| text(base, lang, depth, o))?;
            out.push('^');
            bracket(is_compound(exp), ROUND, out, |o| text(exp, lang, depth, o))?;
        }
        MathNode::Sub { base, index } => {
            text(base, lang, depth, out)?;
            out.push('_');
            text(index, lang, depth, out)?;
        }
        MathNode::Sym { text } => out.push_str(text),
        MathNode::Num { text } => out.push_str(&localize(text, lang)),
        MathNode::Mul { items } => {
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push('·');
                }
                bracket(is_sum(item), ROUND, out, |o| text(item, lang, depth, o))?;
            }
        }
        MathNode::Call { name, arg } => {
            out.push_str(name);
            bracket(true, ROUND, out, |o| text(arg, lang, depth, o))?;
        }
        MathNode::Sum { items } => {
            for (i, term) in items.iter().enumerate() {
                out.push_str(match (i, term.minus) {
                    (0, false) => "",
                    (0, true) => "\u{2212}",
                    (_, false) => " + ",
                    (_, true) => " \u{2212} ",
                });
                bracket(term.minus && is_sum(&term.node), ROUND, out, |o| {
                    text(&term.node, lang, depth, o)
                })?;
            }
        }
    }
    Some(())
}

/// Имена LaTeX для греческих букв, которые встречаются в CONTROL.
const GREEK: &[(char, &str)] = &[
    ('α', "\\alpha "),
    ('γ', "\\gamma "),
    ('δ', "\\delta "),
    ('ε', "\\varepsilon "),
    ('η', "\\eta "),
    ('λ', "\\lambda "),
    ('μ', "\\mu "),
    ('ξ', "\\xi "),
    ('π', "\\pi "),
    ('σ', "\\sigma "),
    ('τ', "\\tau "),
    ('φ', "\\varphi "),
    ('ψ', "\\psi "),
    ('ω', "\\omega "),
    ('Φ', "\\Phi "),
];

/// Обозначение в LaTeX. Служебные знаки экранируются: текст может быть чужим.
fn symbol(text: &str, out: &mut String) {
    let word = text.chars().count() > 1 && text.chars().all(char::is_alphabetic);
    if word {
        out.push_str("\\mathrm{");
    }
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\backslash "),
            '{' | '}' | '$' | '&' | '#' | '%' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '^' | '~' => out.push(' '),
            _ => match GREEK.iter().find(|(g, _)| *g == c) {
                Some((_, name)) => out.push_str(name),
                None => out.push(c),
            },
        }
    }
    if word {
        out.push('}');
    }
}

fn latex(node: &MathNode, lang: Lang, depth: u32, out: &mut String) -> Option<()> {
    let depth = depth.checked_sub(1)?;
    match node {
        MathNode::Frac { num, den } => {
            out.push_str("\\frac{");
            latex(num, lang, depth, out)?;
            out.push_str("}{");
            latex(den, lang, depth, out)?;
            out.push('}');
        }
        MathNode::Pow { base, exp } => {
            bracket(is_compound(base), LARGE, out, |o| latex(base, lang, depth, o))?;
            out.push_str("^{");
            latex(exp, lang, depth, out)?;
            out.push('}');
        }
        MathNode::Sub { base, index } => {
            latex(base, lang, depth, out)?;
            out.push_str("_{");
            latex(index, lang, depth, out)?;
            out.push('}');
        }
        MathNode::Sym { text } => symbol(text, out),
        // запятая без скобок получила бы в LaTeX лишний пробел
        MathNode::Num { text } => match lang {
            Lang::Ru => out.push_str(&text.replace('.', "{,}")),
            Lang::En => out.push_str(text),
        },
        MathNode::Mul { items } => {
            for (i, item) in items.iter().enumerate() {
                // два числа рядом без знака читались бы одним
                if i > 0 && matches!(item, MathNode::Num { .. } | MathNode::Pow { .. }) {
                    out.push_str("\\cdot ");
                } else if i > 0 {
                    out.push_str("\\,");
                }
                bracket(is_sum(item), LARGE, out, |o| latex(item, lang, depth, o))?;
            }
        }
        MathNode::Call { name, arg } => {
            // Имя — только из известных: остальное идёт прямым шрифтом с экранированием
            match name.as_str() {
                "sin" | "cos" | "exp" => {
                    out.push('\\');
                    out.push_str(name);
                }
                _ => symbol(name, out),
            }
            bracket(true, LARGE, out, |o| latex(arg, lang, depth, o))?;
        }
        MathNode::Sum { items } => {
            for (i, term) in items.iter().enumerate() {
                out.push_str(match (i, term.minus) {
                    (0, false) => "",
                    (_, false) => "+",
                    (_, true) => "-",
                });
                bracket(term.minus && is_sum(&term.node), LARGE, out, |o| {
                    latex(&term.node, lang, depth, o)
                })?;
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sym(text: &str) -> MathNode {
        MathNode::Sym { text: text.into() }
    }
    fn num(text: &str) -> MathNode {
        MathNode::Num { text: text.into() }
    }
    fn plus(items: Vec<MathNode>) -> MathNode {
        MathNode::Sum { items: items.into_iter().map(|node| Term { minus: false, node }).collect() }
    }

    /// K/(0,73·p + 1)² в трёх видах.
    #[test]
    fn one_formula_three_ways() {
        let link = MathNode::Frac {
            num: Box::new(sym("K")),
            den: Box::new(MathNode::Pow {
                base: Box::new(plus(vec![
                    MathNode::Mul { items: vec![num("0.73"), sym("p")] },
                    num("1"),
                ])),
                exp: Box::new(num("2")),
            }),
        };
        let at = |style, lang| write(&link, style, lang);
        assert_eq!(at(FormulaStyle::Text, Lang::Ru).unwrap(), "K/((0,73·p + 1)^2)");
        assert_eq!(
            at(FormulaStyle::Latex, Lang::Ru).unwrap(),
            "\\frac{K}{\\left(0{,}73\\,p+1\\right)^{2}}"
        );
        assert_eq!(at(FormulaStyle::Text, Lang::En).unwrap(), "K/((0.73·p + 1)^2)");
        assert_eq!(at(FormulaStyle::Mathcad, Lang::Ru), None);
    }

    #[test]
    fn functions_keep_their_brackets() {
        let arg = MathNode::Mul { items: vec![num("0.5"), sym("t")] };
        let wave = MathNode::Call { name: "cos".into(), arg: Box::new(arg) };
        let at = |style| write(&wave, style, Lang::Ru).unwrap();
        assert_eq!(at(FormulaStyle::Text), "cos(0,5·t)");
        assert_eq!(at(FormulaStyle::Latex), "\\cos\\left(0{,}5\\,t\\right)");
    }

    /// Чужой текст не становится командой LaTeX.
    #[test]
    fn foreign_text_is_escaped() {
        let evil = write(&sym("\\href{x}"), FormulaStyle::Latex, Lang::En).unwrap();
        assert!(!evil.contains("\\href"), "{evil}");
        assert_eq!(write(&sym("τ"), FormulaStyle::Latex, Lang::En).unwrap(), "\\tau ");
    }

    #[test]
    fn deep_tree_is_refused() {
        let mut node = sym("p");
        for _ in 0..200 {
            node = MathNode::Pow { base: Box::new(node), exp: Box::new(num("2")) };
        }
        assert_eq!(write(&node, FormulaStyle::Text, Lang::En), None);
    }
}
