//! Formulas (step 57, grammar module `formulas`): a value written in
//! mathematical notation, `the torque · the speed`, `√(the area)`,
//! `|the error|`, `⌊the total / 4⌋`, `the speed²`. Operators have their
//! usual precedence: `+` and `−`, then `·` and `/`, then a minus sign,
//! then powers (`^`, or a superscript), which group to the right. The
//! atoms are the factors of the words (`the flow`, `9.81`, `(…)`) and the
//! functions. A value is written in words or as a formula, never both.

use super::*;
use crate::ir::Function;

/// A part of a formula without the mark of a formula: only a whole value
/// is marked, so `(the a + 1)²` and `(the a plus 1)²` read the same and the
/// canonical print (`print/formulas.rs`) never changes what was read.
fn bare(e: Expr) -> Expr {
    match e {
        Expr::Formula(inner) => *inner,
        other => other,
    }
}

impl<'t> Parser<'t> {
    /// A `-` on the line of the token before it: a minus, not the dash that
    /// begins an item.
    fn inline_dash(&self) -> bool {
        matches!(self.peek(), Tok::Dash)
            && self.i > 0
            && self.tokens[self.i - 1].pos.line == self.tokens[self.i].pos.line
    }

    fn eat_op(&mut self, o: &str) -> bool {
        if matches!(self.peek(), Tok::Op(x) if *x == o) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_minus(&mut self) -> bool {
        if self.inline_dash() {
            self.bump();
            return true;
        }
        self.eat_op("−")
    }

    /// A value that begins as only a formula can: a minus sign or a function.
    pub(super) fn at_formula_start(&self) -> bool {
        matches!(
            self.peek(),
            Tok::Op("−" | "√" | "|" | "⌊" | "⌈") | Tok::Call(_)
        ) || self.inline_dash()
    }

    /// An operator of a formula after a factor.
    pub(super) fn at_formula_operator(&self) -> bool {
        matches!(
            self.peek(),
            Tok::Op("+" | "−" | "·" | "/" | "^") | Tok::Super(_)
        ) || self.inline_dash()
    }

    /// A formula, its first atom already read when given.
    pub(super) fn formula(&mut self, first: Option<Expr>) -> Result<Expr, Error> {
        let e = self.sum(first)?;
        for w in ["plus", "minus", "times"] {
            if self.is_word(w) {
                return Err(Error::at(
                    self.pos(),
                    format!(
                        "a value is written in words or as a formula, not both: \"{w}\" after a formula (write {}, or the whole value in words)",
                        match w {
                            "plus" => "\"+\"",
                            "minus" => "\"−\"",
                            _ => "\"·\"",
                        }
                    ),
                ));
            }
        }
        Ok(Expr::Formula(Box::new(e)))
    }

    fn sum(&mut self, first: Option<Expr>) -> Result<Expr, Error> {
        let mut e = self.product(first)?;
        loop {
            let op = if self.eat_op("+") {
                BinOp::Plus
            } else if self.eat_minus() {
                BinOp::Minus
            } else {
                return Ok(e);
            };
            let rhs = self.product(None)?;
            e = Expr::Binary(op, Box::new(e), Box::new(rhs));
        }
    }

    fn product(&mut self, first: Option<Expr>) -> Result<Expr, Error> {
        let mut e = self.signed(first)?;
        loop {
            let op = if self.eat_op("·") {
                BinOp::Times
            } else if self.eat_op("/") {
                BinOp::Divide
            } else {
                return Ok(e);
            };
            let rhs = self.signed(None)?;
            e = Expr::Binary(op, Box::new(e), Box::new(rhs));
        }
    }

    /// A minus sign binds less tightly than a power: `−x²` is `−(x²)`.
    fn signed(&mut self, first: Option<Expr>) -> Result<Expr, Error> {
        if first.is_none() && self.eat_minus() {
            return Ok(Expr::Negative(Box::new(self.signed(None)?)));
        }
        self.raised(first)
    }

    fn raised(&mut self, first: Option<Expr>) -> Result<Expr, Error> {
        let base = bare(match first {
            Some(e) => e,
            None => self.atom()?,
        });
        let pos = self.pos();
        if let Tok::Super(digits) = self.peek().clone() {
            self.bump();
            let exponent = match digits.strip_prefix('-') {
                Some(abs) if !abs.is_empty() && !abs.contains('-') => {
                    Expr::Negative(Box::new(Expr::Number(abs.to_string(), pos)))
                }
                None if !digits.contains('-') => Expr::Number(digits, pos),
                _ => {
                    return Err(Error::at(
                        pos,
                        "an exponent in superscript is a whole number (², ⁻¹)",
                    ));
                }
            };
            return Ok(Expr::Binary(
                BinOp::Raise,
                Box::new(base),
                Box::new(exponent),
            ));
        }
        if self.eat_op("^") {
            let exponent = self.signed(None)?;
            return Ok(Expr::Binary(
                BinOp::Raise,
                Box::new(base),
                Box::new(exponent),
            ));
        }
        Ok(base)
    }

    /// A function, or a factor of the words.
    fn atom(&mut self) -> Result<Expr, Error> {
        let pos = self.pos();
        let enclosed = |p: &mut Self, f: Function, close: &'static str| {
            p.bump();
            let v = bare(p.value()?);
            if !p.eat_op(close) {
                return p.error(&format!("\"{close}\""));
            }
            Ok(Expr::Apply(f, vec![v], pos))
        };
        match self.peek().clone() {
            Tok::Op("|") => enclosed(self, Function::Abs, "|"),
            Tok::Op("⌊") => enclosed(self, Function::Floor, "⌋"),
            Tok::Op("⌈") => enclosed(self, Function::Ceiling, "⌉"),
            Tok::Op("√") => {
                self.bump();
                self.punct(Tok::LParen)?;
                let v = bare(self.value()?);
                self.punct(Tok::RParen)?;
                Ok(Expr::Apply(Function::Sqrt, vec![v], pos))
            }
            Tok::Call(name) => {
                self.bump();
                let mut args = vec![bare(self.value()?)];
                while matches!(self.peek(), Tok::Comma) {
                    self.bump();
                    args.push(bare(self.value()?));
                }
                self.punct(Tok::RParen)?;
                let f = match name {
                    "sqrt" => Function::Sqrt,
                    "abs" => Function::Abs,
                    "min" => Function::Min,
                    "max" => Function::Max,
                    "exp" => Function::Exp,
                    "ln" => Function::Ln,
                    "sin" => Function::Sin,
                    "cos" => Function::Cos,
                    "tan" => Function::Tan,
                    "floor" => Function::Floor,
                    _ => Function::Ceiling,
                };
                let several = matches!(f, Function::Min | Function::Max);
                if several != (args.len() > 1) {
                    return Err(Error::at(
                        pos,
                        if several {
                            format!("{name}( takes two values or more, separated by commas")
                        } else {
                            format!("{name}( takes one value")
                        },
                    ));
                }
                Ok(Expr::Apply(f, args, pos))
            }
            _ => self.factor(),
        }
    }
}
