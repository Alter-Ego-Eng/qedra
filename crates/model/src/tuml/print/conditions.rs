//! Conditions and values in words.

use super::*;

/// A condition: and/or chains, `not (…)`, comparisons.
pub(super) fn condition(element: &str, e: &Expr) -> Result<String> {
    match e {
        Expr::Binary {
            op: op @ (BinaryOp::And | BinaryOp::Or),
            lhs,
            rhs,
        } => {
            let word = if *op == BinaryOp::And { "and" } else { "or" };
            // Left operand: same connector continues the chain; the other needs ( ).
            let l = match is_connector(lhs) {
                Some(w) if w == word => condition(element, lhs)?,
                Some(_) => format!("({})", condition(element, lhs)?),
                None if is_quantifier(lhs) => format!("({})", clause(element, lhs)?),
                None => clause(element, lhs)?,
            };
            let r = if is_connector(rhs).is_some() || is_quantifier(rhs) {
                format!("({})", condition(element, rhs)?)
            } else {
                clause(element, rhs)?
            };
            Ok(format!("{l} {word} {r}"))
        }
        _ => clause(element, e),
    }
}

/// A part of `are distinct` or `is one of`: its key in the plural and its
/// path from the innermost list out (`the ids of the literals of the enums`).
pub(crate) fn collected(p: &crate::ir::Collected) -> String {
    let mut names: Vec<String> = Vec::new();
    if let Some(k) = &p.key {
        let w = words(last_segment(k));
        let (head, last) = match w.rsplit_once(' ') {
            Some((h, l)) => (format!("{h} "), l.to_string()),
            None => (String::new(), w.clone()),
        };
        names.push(format!("{head}{}", crate::naming::plural(&last)));
    }
    names.extend(p.path.iter().rev().map(|a| words(last_segment(a))));
    format!("the {}", names.join(" of the "))
}

pub(super) fn clause(element: &str, e: &Expr) -> Result<String> {
    match e {
        Expr::Unary {
            op: UnaryOp::Not,
            operand,
        } => Ok(format!("not ({})", condition(element, operand)?)),
        Expr::Reachable {
            value: v,
            origin,
            edges,
            source,
            target,
        } => Ok(format!(
            "{} is reachable from {} through the {} from the {} to the {}",
            value(element, v, 0)?,
            value(element, origin, 0)?,
            words(last_segment(edges)),
            words(last_segment(source)),
            words(last_segment(target))
        )),
        Expr::TextTest { text, shape } => Ok(format!(
            "{} {}",
            value(element, text, 0)?,
            match shape {
                crate::ir::TextShape::CapitalFirst => "starts with a capital letter",
                crate::ir::TextShape::LowercaseFirst => "starts with a lowercase letter",
                crate::ir::TextShape::LettersAndDigits => "has only letters and digits",
                crate::ir::TextShape::DigitFirst => "starts with a digit",
            }
        )),
        Expr::Presence { value: v, present } => Ok(format!(
            "{} is {}",
            value(element, v, 0)?,
            if *present { "present" } else { "absent" }
        )),
        Expr::Contains { text, part } => Ok(format!(
            "{} contains {}",
            value(element, text, 0)?,
            value(element, part, 0)?
        )),
        Expr::Exists { var, list, body } => {
            let v = words(var);
            Ok(format!(
                "there is {} {v} of the {} such that {}",
                article(&v, false),
                words(last_segment(list)),
                condition(element, body)?
            ))
        }
        // The objects of an end of an association (step 28d).
        Expr::LinkedEach {
            all,
            var,
            end,
            body,
        } => {
            let v = words(var);
            let list = words(last_segment(end));
            let body = condition(element, body)?;
            Ok(if *all {
                format!("for each {v} of the {list}, {body}")
            } else {
                format!(
                    "there is {} {v} of the {list} such that {body}",
                    article(&v, false)
                )
            })
        }
        Expr::ElementsOf {
            all,
            var,
            object,
            list,
            body,
        } => {
            let v = words(var);
            let list = words(last_segment(list));
            let object = value(element, object, 3)?;
            let body = condition(element, body)?;
            Ok(if *all {
                format!("for each {v} of the {list} of {object}, {body}")
            } else {
                format!(
                    "there is {} {v} of the {list} of {object} such that {body}",
                    article(&v, false)
                )
            })
        }
        Expr::Parts {
            all,
            var,
            object,
            body,
        } => {
            let v = words(var);
            let object = value(element, object, 3)?;
            let body = condition(element, body)?;
            Ok(if *all {
                format!("for each {v} of the parts of {object}, {body}")
            } else {
                format!(
                    "there is {} {v} of the parts of {object} such that {body}",
                    article(&v, false)
                )
            })
        }
        Expr::Distinct {
            var,
            list,
            filter,
            same,
            ..
        } => {
            // `same` is `K1 of var = K1 of other and …`: each key is the
            // chain of attributes read from the first element.
            fn keys<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) -> bool {
                match e {
                    Expr::Binary {
                        op: BinaryOp::And,
                        lhs,
                        rhs,
                    } => keys(lhs, out) && keys(rhs, out),
                    Expr::Binary {
                        op: BinaryOp::Eq,
                        lhs,
                        ..
                    } => {
                        out.push(lhs);
                        true
                    }
                    _ => false,
                }
            }
            fn path(e: &Expr, var: &str) -> Option<Vec<String>> {
                match e {
                    Expr::Member { object, attr } => {
                        let mut p = vec![words(last_segment(attr))];
                        if !matches!(object.as_ref(), Expr::ParamRef { name } if name == var) {
                            p.extend(path(object, var)?);
                        }
                        Some(p)
                    }
                    _ => None,
                }
            }
            let mut found = Vec::new();
            let mut parts = Vec::new();
            if keys(same, &mut found) {
                for k in found {
                    match path(k, var) {
                        Some(p) => parts.push(format!("the same {}", p.join(" of the "))),
                        None => {
                            return err(
                                element,
                                "a key of \"no two\" must be read from the element",
                            );
                        }
                    }
                }
            } else {
                return err(element, "\"no two\" compares keys with \"is equal to\"");
            }
            let filter = match filter.as_ref() {
                Expr::BoolLit { value: true } => String::new(),
                f => format!(" such that {}", condition(element, f)?),
            };
            Ok(format!(
                "no two {}{filter} have {}",
                words(last_segment(list)),
                parts.join(" and ")
            ))
        }
        // `the ids of the literals of the enums followed by … are
        // distinct`: each part names its key (in the plural) and its path
        // from the innermost list out.
        Expr::AllDistinct { parts } => {
            let written: Vec<String> = parts.iter().map(collected).collect();
            Ok(format!("{} are distinct", written.join(" followed by ")))
        }
        // `the element of the span is one of the ids of the classes of the
        // source followed by …` (step 28c): each part read from the object.
        Expr::OneOf {
            value: v,
            object,
            parts,
        } => {
            let o = value(element, object, 0)?;
            let written: Vec<String> = parts
                .iter()
                .map(|p| format!("{} of {o}", collected(p)))
                .collect();
            Ok(format!(
                "{} is one of {}",
                value(element, v, 0)?,
                written.join(" followed by ")
            ))
        }
        Expr::ForAll { var, list, body } => Ok(format!(
            "for each {} of the {}, {}",
            words(var),
            words(last_segment(list)),
            condition(element, body)?
        )),
        Expr::Consecutive {
            var,
            next,
            list,
            body,
        } => Ok(format!(
            "for each {} and the {} of the {}, {}",
            words(var),
            words(next),
            words(last_segment(list)),
            condition(element, body)?
        )),
        Expr::EachWord {
            all,
            var,
            text,
            body,
        } => Ok(if *all {
            format!(
                "for each word {} of {}, {}",
                words(var),
                value(element, text, 3)?,
                condition(element, body)?
            )
        } else {
            format!(
                "there is a word {} of {} such that {}",
                words(var),
                value(element, text, 3)?,
                condition(element, body)?
            )
        }),
        Expr::Binary { op, lhs, rhs } => {
            let rel = match op {
                BinaryOp::Eq => "is equal to",
                BinaryOp::Ne => "is not equal to",
                BinaryOp::Gt => "is greater than",
                BinaryOp::Lt => "is less than",
                BinaryOp::Ge => "is at least",
                BinaryOp::Le => "is at most",
                _ => return err(element, "a condition must be a comparison"),
            };
            Ok(format!(
                "{} {rel} {}",
                value(element, lhs, 0)?,
                value(element, rhs, 0)?
            ))
        }
        _ => err(element, "a condition must be a comparison"),
    }
}

/// A condition as the hand-written printer writes it (a second opinion
/// in the tests; [`super::super::printed::condition_text`] prints them).
pub fn hand_condition_text(e: &Expr) -> Result<String> {
    condition("", e)
}

/// A value as the hand-written printer writes it.
pub fn hand_value_text(e: &Expr) -> Result<String> {
    value("", e, 0)
}

/// A value; `min` is the precedence the context requires
/// (0 any, 1 plus/minus, 2 times, 3 a single factor).
/// A position in `the character AT of …` (step 35e): a whole number or
/// `the NAME` as it is, any other value in parentheses, so that the `of`
/// after it is never read as part of the value.
fn position(element: &str, e: &Expr) -> Result<String> {
    Ok(match e {
        Expr::IntLit { value } if *value >= 0 => value.to_string(),
        Expr::AttrRef { .. } | Expr::DerivedRef { .. } | Expr::ParamRef { .. } => {
            value(element, e, 3)?
        }
        _ => format!("({})", value(element, e, 0)?),
    })
}

pub(super) fn value(element: &str, e: &Expr, min: u8) -> Result<String> {
    let (text, prec) = match e {
        Expr::BoolLit { value } => (value.to_string(), 3),
        Expr::IntLit { value } if *value < 0 => (format!("negative {}", value.unsigned_abs()), 3),
        Expr::IntLit { value } => (value.to_string(), 3),
        Expr::DecimalLit { value } => match value.strip_prefix('-') {
            Some(abs) => (format!("negative {abs}"), 3),
            None => (value.clone(), 3),
        },
        Expr::StringLit { value } => (
            format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")),
            3,
        ),
        Expr::EnumLit { literal } => (last_segment(literal).to_string(), 3),
        Expr::AttrRef { attr } => (format!("the {}", words(last_segment(attr))), 3),
        Expr::DerivedRef { derived } => (format!("the {}", words(last_segment(derived))), 3),
        Expr::ParamRef { name } => (format!("the {}", words(name)), 3),
        Expr::Before { attr } => (
            format!("the {} before the event", words(last_segment(attr))),
            3,
        ),
        Expr::Count { list } => (
            format!("the number of the {}", words(last_segment(list))),
            3,
        ),
        Expr::Sum { list } => (format!("the sum of the {}", words(last_segment(list))), 3),
        Expr::LinkedCount { end } => (format!("the number of the {}", words(last_segment(end))), 3),
        Expr::Member { object, attr } => (
            format!(
                "the {} of {}",
                words(last_segment(attr)),
                value(element, object, 3)?
            ),
            3,
        ),
        // The far end of an association, by its name (step 28d).
        Expr::Linked { end } => (format!("the {}", words(last_segment(end))), 3),
        Expr::LinkedFrom { object, end } => (
            format!(
                "the {} of {}",
                words(last_segment(end)),
                value(element, object, 3)?
            ),
            3,
        ),
        Expr::EndOf { list, which } => (
            format!(
                "the {} of the {}",
                match which {
                    crate::ir::ListEnd::First => "first",
                    crate::ir::ListEnd::Last => "last",
                },
                words(last_segment(list))
            ),
            3,
        ),
        Expr::Extreme { list, extremum, .. } => (
            format!(
                "the {} of the {}",
                match extremum {
                    crate::ir::Extremum::Largest => "largest",
                    crate::ir::Extremum::Smallest => "smallest",
                },
                words(last_segment(list))
            ),
            3,
        ),
        Expr::Length { text } => (format!("the length of {}", value(element, text, 3)?), 3),
        Expr::Invoke { operation, args } => {
            let mut s = format!("the result of {}", words(last_segment(operation)));
            if !args.is_empty() {
                let args: Vec<String> = args
                    .iter()
                    .map(|a| value(element, a, 0))
                    .collect::<Result<_>>()?;
                s.push_str(&format!(" with ({})", args.join(", ")));
            }
            (s, 3)
        }
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => (format!("negative {}", value(element, operand, 3)?), 3),
        Expr::Binary {
            op: op @ (BinaryOp::Add | BinaryOp::Sub),
            lhs,
            rhs,
        } => {
            let w = if *op == BinaryOp::Add {
                "plus"
            } else {
                "minus"
            };
            (
                format!(
                    "{} {w} {}",
                    value(element, lhs, 1)?,
                    value(element, rhs, 2)?
                ),
                1,
            )
        }
        // Read at the level of `times`: a factor around it needs
        // parentheses, and so does an exponent that is not one factor.
        Expr::PowerOfTwo { exponent } => (
            format!("2 to the power of {}", value(element, exponent, 3)?),
            2,
        ),
        // `the width in millimetres`: at the level of a power, around one
        // factor (or a power of two).
        // `1.8 square metres`: a number written with its unit.
        Expr::Convert {
            value: v,
            unit,
            factor: 1,
        } if matches!(**v, Expr::IntLit { value } if value >= 0)
            || matches!(&**v, Expr::DecimalLit { value } if !value.starts_with('-')) =>
        {
            (format!("{} {}", value(element, v, 3)?, unit.name), 3)
        }
        Expr::Convert { value: v, unit, .. } => {
            let min = if matches!(**v, Expr::PowerOfTwo { .. }) {
                2
            } else {
                3
            };
            (format!("{} in {}", value(element, v, min)?, unit.name), 2)
        }
        Expr::Binary {
            op: BinaryOp::Mul,
            lhs,
            rhs,
        } => (
            format!(
                "{} times {}",
                value(element, lhs, 2)?,
                value(element, rhs, 3)?
            ),
            2,
        ),
        Expr::Choice { .. } => {
            // A chain of cases: `(A if C, B if D, otherwise E)`.
            let mut parts = Vec::new();
            let mut e = e;
            while let Expr::Choice {
                condition: c,
                chosen,
                other,
            } = e
            {
                parts.push(format!(
                    "{} if {}",
                    value(element, chosen, 0)?,
                    condition(element, c)?
                ));
                e = other;
            }
            parts.push(format!("otherwise {}", value(element, e, 0)?));
            (format!("({})", parts.join(", ")), 3)
        }
        Expr::Accumulate {
            var,
            list,
            value: v,
        } => (
            format!(
                "(the sum, for each {} of the {}, of {})",
                words(var),
                words(last_segment(list)),
                value(element, v, 0)?
            ),
            3,
        ),
        Expr::LinkedSum { var, end, value: v } => (
            format!(
                "(the sum, for each {} of the {}, of {})",
                words(var),
                words(last_segment(end)),
                value(element, v, 0)?
            ),
            3,
        ),
        Expr::Repeat {
            var,
            start,
            step,
            stop,
            rounds,
        } => (
            format!(
                "(starting at {}, the {} becomes {} until {}, at most {rounds} times)",
                value(element, start, 0)?,
                words(var),
                value(element, step, 0)?,
                condition(element, stop)?
            ),
            3,
        ),
        Expr::Concat { first, second } => (
            format!(
                "{} followed by {}",
                value(element, first, 1)?,
                value(element, second, 2)?
            ),
            1,
        ),
        Expr::Slice { text, start, end } => {
            let t = value(element, text, 3)?;
            if start == end {
                (
                    format!("the character {} of {t}", position(element, start)?),
                    3,
                )
            } else {
                (
                    format!(
                        "the characters {} to {} of {t}",
                        position(element, start)?,
                        position(element, end)?
                    ),
                    3,
                )
            }
        }
        Expr::Lowercase { text } => (format!("the lowercase of {}", value(element, text, 3)?), 3),
        Expr::Spell {
            var,
            index,
            text,
            value: v,
        } => (
            format!(
                "(the concatenation, for each character {} at position {} of {}, of {})",
                words(var),
                words(index),
                value(element, text, 3)?,
                value(element, v, 0)?
            ),
            3,
        ),
        // A formula (step 57): a whole value, in parentheses inside words.
        Expr::Formula { body } => (super::formulas::formula(element, body)?, 0),
        Expr::Apply { .. }
        | Expr::Binary {
            op: BinaryOp::Div | BinaryOp::Pow,
            ..
        } => (super::formulas::formula(element, e)?, 0),
        _ => return err(element, "a condition cannot be used as a value"),
    };
    Ok(if prec < min {
        format!("({text})")
    } else {
        text
    })
}
