//! Formulas printed in their canonical notation (step 57): `+`, `−`, `·`,
//! `/`, exponents in superscript (`x²`, `x⁻¹`) or after `^`, `√(…)`,
//! `|…|`, `⌊…⌋`, `⌈…⌉` and `min(…, …)`. Arithmetic inside a formula is
//! printed in its notation, whether it was written so or in words in
//! parentheses: the parser reads both the same (`syntax/formulas.rs`).
//! The other words inside a formula are its factors.

use super::conditions::value;
use super::*;
use crate::ir::{BinaryOp, Function, UnaryOp};

/// A formula's body, without parentheses around it.
pub(super) fn formula(element: &str, e: &Expr) -> Result<String> {
    Ok(level(element, e)?.0)
}

/// The text of a part of a formula, in parentheses below level `min`:
/// 1 sums, 2 products, 3 signed values, 4 powers, 5 atoms.
fn at(element: &str, e: &Expr, min: u8) -> Result<String> {
    let (text, prec) = level(element, e)?;
    Ok(if prec < min {
        format!("({text})")
    } else {
        text
    })
}

fn superscript(n: i64) -> String {
    n.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            _ => '⁹',
        })
        .collect()
}

fn level(element: &str, e: &Expr) -> Result<(String, u8)> {
    Ok(match e {
        // A formula in a formula was written in parentheses.
        Expr::Formula { body } => (format!("({})", formula(element, body)?), 5),
        Expr::Binary {
            op: op @ (BinaryOp::Add | BinaryOp::Sub),
            lhs,
            rhs,
        } => (
            format!(
                "{} {} {}",
                at(element, lhs, 1)?,
                if *op == BinaryOp::Add { "+" } else { "−" },
                at(element, rhs, 2)?
            ),
            1,
        ),
        Expr::Binary {
            op: op @ (BinaryOp::Mul | BinaryOp::Div),
            lhs,
            rhs,
        } => (
            format!(
                "{} {} {}",
                at(element, lhs, 2)?,
                if *op == BinaryOp::Mul { "·" } else { "/" },
                at(element, rhs, 3)?
            ),
            2,
        ),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => (format!("−{}", at(element, operand, 3)?), 3),
        Expr::IntLit { value } if *value < 0 => (format!("−{}", value.unsigned_abs()), 3),
        Expr::DecimalLit { value } if value.starts_with('-') => (format!("−{}", &value[1..]), 3),
        Expr::Binary {
            op: BinaryOp::Pow,
            lhs,
            rhs,
        } => {
            let base = at(element, lhs, 5)?;
            let exponent = match rhs.as_ref() {
                Expr::IntLit { value } => superscript(*value),
                other => format!("^{}", at(element, other, 3)?),
            };
            (format!("{base}{exponent}"), 4)
        }
        Expr::Apply {
            function,
            argument,
            others,
        } => {
            let arg = formula(element, argument)?;
            let text = match function {
                Function::Sqrt => format!("√({arg})"),
                Function::Abs => format!("|{arg}|"),
                Function::Floor => format!("⌊{arg}⌋"),
                Function::Ceiling => format!("⌈{arg}⌉"),
                Function::Min
                | Function::Max
                | Function::Exp
                | Function::Ln
                | Function::Sin
                | Function::Cos
                | Function::Tan => {
                    let mut args = vec![arg];
                    for o in others {
                        args.push(formula(element, o)?);
                    }
                    let name = format!("{function:?}").to_lowercase();
                    format!("{name}({})", args.join(", "))
                }
            };
            (text, 5)
        }
        // A factor of the words: in parentheses unless it is one.
        other => (value(element, other, 3)?, 5),
    })
}

#[cfg(test)]
mod tests {
    use crate::tuml::{parse, print};

    fn model(value: &str) -> String {
        format!(
            "Model M, version 1.\n\nA Motor has:\n  - x: integer from 0 to 100, initially 0\n  - y: integer from 0 to 100, initially 0\n\nThe c of a Motor is {value}.\n"
        )
    }

    /// The value as `qed fmt` prints it, after checking that reading the
    /// print gives what was read.
    fn canonical(value: &str) -> String {
        let read = parse(&model(value)).unwrap_or_else(|e| panic!("{value}: {e}"));
        let printed = print(&read).unwrap();
        let again = parse(&printed).unwrap_or_else(|e| panic!("{printed}: {e}"));
        assert_eq!(read, again, "{value} printed as {printed}");
        let line = printed.lines().find(|l| l.starts_with("The c of")).unwrap();
        line["The c of a Motor is ".len()..line.len() - 1].to_string()
    }

    #[test]
    fn formulas_print_in_their_notation() {
        for (written, printed) in [
            ("the x · the y + 1", "the x · the y + 1"),
            ("the x × the y - 1", "the x · the y − 1"),
            ("(the x + the y)²", "(the x + the y)²"),
            ("(the x plus the y)^2", "(the x + the y)²"),
            ("−the x²", "−the x²"),
            ("the x^(1 / 2)", "the x^(1 / 2)"),
            ("the x⁻¹", "the x⁻¹"),
            ("2^the x^the y", "2^the x^the y"),
            ("(2^the x)^the y", "(2^the x)^the y"),
            ("the x − (the y − 1)", "the x − (the y − 1)"),
            ("|the x - the y|", "|the x − the y|"),
            ("⌊the x / 2⌋", "⌊the x / 2⌋"),
            ("⌈the x / 2⌉ + 1", "⌈the x / 2⌉ + 1"),
            ("sqrt(the x)", "√(the x)"),
            ("abs(the x − the y)", "|the x − the y|"),
            ("min(the x, the y, 3)", "min(the x, the y, 3)"),
            ("max(the x, 1) · 2", "max(the x, 1) · 2"),
            ("ln(the x) / exp(the y)", "ln(the x) / exp(the y)"),
            ("the x · −2", "the x · −2"),
        ] {
            assert_eq!(canonical(written), printed, "{written}");
        }
    }

    #[test]
    fn words_stay_words() {
        assert_eq!(canonical("the x"), "the x");
        assert_eq!(
            canonical("the x plus the y times 2"),
            "the x plus the y times 2"
        );
        assert_eq!(
            canonical("the x plus (the y · 2)"),
            "the x plus (the y · 2)"
        );
    }

    #[test]
    fn words_and_formulas_do_not_mix() {
        for wrong in [
            "the x + 1 plus 2",
            "the x · 2 times 3",
            "min(the x)",
            "sqrt(the x, the y)",
            "|the x",
        ] {
            assert!(parse(&model(wrong)).is_err(), "{wrong}");
        }
    }
}
