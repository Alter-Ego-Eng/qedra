//! Formulas (step 57): `the torque · the speed`, `|the error|`, `the
//! speed²`. The canonical IR keeps each formula as written (`Formula`,
//! `Apply`, the operators `Div` and `Pow`), so that it prints back in the
//! notation its author chose. [`expand`] writes what the language already
//! has in its place, so that the gate, the generators and the interpreter
//! read plain expressions:
//!
//! - a formula is its body;
//! - a power with a whole exponent written as a number is a product
//!   (`x³` is `x · x · x`, `x⁰` is 1);
//! - `|x|` is `(-x if x < 0, otherwise x)`, `min(a, b)` is `(a if a ≤ b,
//!   otherwise b)`, `max(a, b)` is `(a if a ≥ b, otherwise b)`;
//! - `⌊x / k⌋` and `⌈x / k⌉` by a whole number `k` written in the model
//!   are the floor and ceiling of `x` by `k`: `x` the argument, `k` the one
//!   other (what the gate bounds, `lean/Qed/Gate/Ranges/Bounds.lean`).
//!
//! What stays is what needs decimals (step 48): a quotient, another power,
//! the square root, exponential, logarithm and trigonometry, the floor and
//! the ceiling. The gate types them; [`remaining`] names the first one, for
//! the targets that do not generate them yet.

use crate::ir::{BinaryOp, Expr, Function, Model, UnaryOp};

/// The largest whole exponent written out as a product.
const PRODUCT: i64 = 16;

/// The model with every formula expanded. A model without formulas is
/// returned unchanged.
pub fn expand(model: &Model) -> Model {
    let json = serde_json::to_value(model).expect("the IR serializes");
    if !has_formula(&json) {
        return model.clone();
    }
    serde_json::from_value(expand_json(json)).expect("expansion keeps the IR's shape")
}

/// One expression with its formulas expanded.
pub fn expand_expr(e: &Expr) -> Expr {
    let json = serde_json::to_value(e).expect("the IR serializes");
    serde_json::from_value(expand_json(json)).expect("expansion keeps the IR's shape")
}

fn has_formula(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(map) => {
            map.contains_key("Formula") || map.values().any(has_formula)
        }
        serde_json::Value::Array(items) => items.iter().any(has_formula),
        _ => false,
    }
}

/// Expressions appear in many places of the IR (effects, guards, rules,
/// postconditions, queries, operations): a walk over its JSON reaches them
/// all. The parts are expanded before the whole.
fn expand_json(v: serde_json::Value) -> serde_json::Value {
    use serde_json::Value as J;
    match v {
        J::Object(map) => {
            let map: serde_json::Map<String, J> =
                map.into_iter().map(|(k, v)| (k, expand_json(v))).collect();
            let formula = map.len() == 1
                && ["Formula", "Binary", "Apply"]
                    .iter()
                    .any(|k| map.contains_key(*k));
            let v = J::Object(map);
            if formula && let Ok(e) = serde_json::from_value::<Expr>(v.clone()) {
                return serde_json::to_value(step(e)).expect("the IR serializes");
            }
            v
        }
        J::Array(items) => J::Array(items.into_iter().map(expand_json).collect()),
        other => other,
    }
}

/// One node written with what the language has, its parts already expanded.
fn step(e: Expr) -> Expr {
    let binary = |op, lhs: &Expr, rhs: &Expr| Expr::Binary {
        op,
        lhs: Box::new(lhs.clone()),
        rhs: Box::new(rhs.clone()),
    };
    let choice = |condition: Expr, chosen: &Expr, other: &Expr| Expr::Choice {
        condition: Box::new(condition),
        chosen: Box::new(chosen.clone()),
        other: Box::new(other.clone()),
    };
    match e {
        Expr::Formula { body } => *body,
        Expr::Binary {
            op: BinaryOp::Pow,
            lhs,
            rhs,
        } => match *rhs {
            Expr::IntLit { value: 0 } => Expr::IntLit { value: 1 },
            Expr::IntLit { value } if (1..=PRODUCT).contains(&value) => {
                let mut product = (*lhs).clone();
                for _ in 1..value {
                    product = binary(BinaryOp::Mul, &product, &lhs);
                }
                product
            }
            rhs => Expr::Binary {
                op: BinaryOp::Pow,
                lhs,
                rhs: Box::new(rhs),
            },
        },
        Expr::Apply {
            function: function @ (Function::Floor | Function::Ceiling),
            argument,
            others,
        } if others.is_empty()
            && matches!(argument.as_ref(), Expr::Binary { op: BinaryOp::Div, rhs, .. }
                if matches!(rhs.as_ref(), Expr::IntLit { value } if *value != 0)) =>
        {
            let Expr::Binary { lhs, rhs, .. } = *argument else {
                unreachable!("matched above")
            };
            Expr::Apply {
                function,
                argument: lhs,
                others: vec![*rhs],
            }
        }
        Expr::Apply {
            function: Function::Abs,
            argument,
            others,
        } if others.is_empty() => {
            let x = argument.as_ref();
            let negative = binary(BinaryOp::Lt, x, &Expr::IntLit { value: 0 });
            let minus = Expr::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(x.clone()),
            };
            choice(negative, &minus, x)
        }
        Expr::Apply {
            function: function @ (Function::Min | Function::Max),
            argument,
            others,
        } => {
            let op = if function == Function::Min {
                BinaryOp::Le
            } else {
                BinaryOp::Ge
            };
            others.into_iter().fold(*argument, |best, x| {
                choice(binary(op.clone(), &best, &x), &best, &x)
            })
        }
        other => other,
    }
}

/// The first part of an expression that expansion leaves and that needs
/// decimals: what a target that does not generate it yet refuses.
pub fn remaining(e: &Expr) -> Option<&'static str> {
    let what = match e {
        Expr::Binary {
            op: BinaryOp::Div, ..
        } => Some("a quotient (`/`), which needs decimals"),
        Expr::Binary {
            op: BinaryOp::Pow, ..
        } => Some("a power whose exponent is not a whole number up to 16, which needs decimals"),
        Expr::Apply { function, .. } => Some(match function {
            Function::Sqrt => "a square root (`√`), which needs decimals",
            Function::Exp => "an exponential (`exp`), which needs decimals",
            Function::Ln => "a logarithm (`ln`), which needs decimals",
            Function::Sin | Function::Cos | Function::Tan => {
                "a trigonometric function, which needs decimals"
            }
            Function::Floor => "a floor (`⌊ ⌋`), which needs decimals or a division",
            Function::Ceiling => "a ceiling (`⌈ ⌉`), which needs decimals or a division",
            Function::Abs => "an absolute value of several arguments",
            Function::Min | Function::Max => "a minimum or maximum that was not expanded",
        }),
        Expr::Formula { .. } => Some("a formula that was not expanded"),
        _ => None,
    };
    what.or_else(|| crate::expr::children(e).into_iter().find_map(remaining))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(n: &str) -> Expr {
        Expr::ParamRef { name: n.into() }
    }
    fn formula(body: Expr) -> Expr {
        Expr::Formula {
            body: Box::new(body),
        }
    }

    #[test]
    fn a_whole_power_is_a_product() {
        let cube = formula(Expr::Binary {
            op: BinaryOp::Pow,
            lhs: Box::new(name("x")),
            rhs: Box::new(Expr::IntLit { value: 3 }),
        });
        let x = Box::new(name("x"));
        let expected = Expr::Binary {
            op: BinaryOp::Mul,
            lhs: Box::new(Expr::Binary {
                op: BinaryOp::Mul,
                lhs: x.clone(),
                rhs: x.clone(),
            }),
            rhs: x,
        };
        assert_eq!(expand_expr(&cube), expected);
        assert_eq!(remaining(&expand_expr(&cube)), None);
    }

    #[test]
    fn abs_min_and_max_are_choices() {
        let e = formula(Expr::Apply {
            function: Function::Max,
            argument: Box::new(Expr::Apply {
                function: Function::Abs,
                argument: Box::new(name("x")),
                others: vec![],
            }),
            others: vec![name("y")],
        });
        let expanded = expand_expr(&e);
        assert!(matches!(expanded, Expr::Choice { .. }));
        assert_eq!(remaining(&expanded), None);
    }

    #[test]
    fn a_quotient_stays_and_is_named() {
        let e = formula(Expr::Apply {
            function: Function::Floor,
            argument: Box::new(Expr::Binary {
                op: BinaryOp::Div,
                lhs: Box::new(name("a")),
                rhs: Box::new(Expr::IntLit { value: 4 }),
            }),
            others: vec![],
        });
        let expanded = expand_expr(&e);
        assert!(matches!(expanded, Expr::Apply { .. }));
        assert_eq!(
            remaining(&expanded),
            Some("a floor (`⌊ ⌋`), which needs decimals or a division")
        );
    }
}
