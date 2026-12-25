//! Walking expressions of the IR, so that every pass sees every
//! subexpression, including the conditions of quantifiers.

use crate::ir::Expr;

/// The direct subexpressions of an expression. Generated from the
/// metamodel (`Expr::children`, step 32d): a new kind of expression is
/// walked by every pass built on this module without editing it.
pub fn children(e: &Expr) -> Vec<&Expr> {
    e.children()
}

/// The direct subexpressions of an expression, to change them.
pub fn children_mut(e: &mut Expr) -> Vec<&mut Expr> {
    e.children_mut()
}

/// The expression with the parameter `from` read as `to`. Binders that
/// rebind `from` are left alone.
pub fn rename_param(e: &Expr, from: &str, to: &str) -> Expr {
    let mut out = e.clone();
    rename_in(&mut out, from, to);
    out
}

fn rename_in(e: &mut Expr, from: &str, to: &str) {
    match e {
        Expr::ParamRef { name } if name == from => *name = to.to_string(),
        // A binder of `from` (the operation `binds` of
        // `model/self/expressions.tuml`) hides it from its body; only the
        // parts it evaluates before binding still read the parameter.
        _ if crate::expressions::binds(e, from) => match e {
            Expr::ElementsOf { object, .. } | Expr::Parts { object, .. } => {
                rename_in(object, from, to)
            }
            Expr::LinkedEach { .. } | Expr::LinkedSum { .. } => {}
            Expr::Repeat { start, .. } => rename_in(start, from, to),
            Expr::Spell { text, .. } => rename_in(text, from, to),
            _ => {}
        },
        _ => {
            for c in children_mut(e) {
                rename_in(c, from, to);
            }
        }
    }
}

/// Whether the expression or any of its subexpressions satisfies `p`.
pub fn any(e: &Expr, p: &impl Fn(&Expr) -> bool) -> bool {
    p(e) || children(e).into_iter().any(|c| any(c, p))
}

/// Whether the expression uses the parameter `name`: the operation `uses`
/// of `model/self/expressions.tuml`, generated (step 35e).
pub fn uses_param(e: &Expr, name: &str) -> bool {
    crate::expressions::uses(e, name)
}

/// Whether the expression reads the list attribute `list` by an aggregate
/// or a quantifier: the operation `reads` of `model/self/expressions.tuml`,
/// generated (step 35e).
pub fn reads_list(e: &Expr, list: &str) -> bool {
    crate::expressions::reads(e, list)
}

/// Whether the expression calls the operation `operation`: the operation
/// `calls` of `model/self/expressions.tuml`, generated (step 35e).
pub fn calls(e: &Expr, operation: &str) -> bool {
    crate::expressions::calls(e, operation)
}

/// The type of an expression of a class (its attributes, its derived values
/// and the model's enumeration values), or `None` when it has none
/// there: what a printer needs to name a derived value's type. The Lean gate
/// is the judge of typing; this follows its rules for well-typed values.
pub fn type_of(model: &crate::ir::Model, e: &Expr) -> Option<crate::ir::TypeRef> {
    use crate::ir::{BinaryOp as B, PrimType as P, TypeRef as T, UnaryOp as U};
    let prim = |prim| Some(T::PrimTypeRef { prim });
    let attr = |id: &str| {
        model
            .classes
            .iter()
            .flat_map(|c| &c.attrs)
            .find(|a| a.id == id)
    };
    match e {
        Expr::BoolLit { .. }
        | Expr::Contains { .. }
        | Expr::Presence { .. }
        | Expr::Reachable { .. }
        | Expr::TextTest { .. }
        | Expr::KindTest { .. } => prim(P::Bool),
        Expr::Exists { .. }
        | Expr::ForAll { .. }
        | Expr::Consecutive { .. }
        | Expr::EachWord { .. }
        | Expr::OneOf { .. }
        | Expr::ElementsOf { .. }
        | Expr::Parts { .. }
        | Expr::Distinct { .. }
        | Expr::AllDistinct { .. }
        | Expr::LinkedEach { .. } => prim(P::Bool),
        Expr::IntLit { .. }
        | Expr::Count { .. }
        | Expr::Length { .. }
        | Expr::Repeat { .. }
        | Expr::Accumulate { .. }
        | Expr::LinkedCount { .. }
        | Expr::PowerOfTwo { .. }
        | Expr::Convert { .. } => prim(P::Int),
        Expr::DecimalLit { .. } => prim(P::Decimal),
        Expr::StringLit { .. }
        | Expr::Concat { .. }
        | Expr::Slice { .. }
        | Expr::Lowercase { .. }
        | Expr::Spell { .. } => prim(P::String),
        Expr::EnumLit { literal } => {
            let (owner, _) = literal.rsplit_once('.')?;
            Some(T::EnumTypeRef {
                target: owner.to_string(),
            })
        }
        Expr::AttrRef { attr: a } | Expr::Before { attr: a } | Expr::Member { attr: a, .. } => {
            Some(read_type(attr(a)?))
        }
        Expr::Sum { list } | Expr::Extreme { list, .. } | Expr::EndOf { list, .. } => {
            Some(attr(list)?.r#type.clone())
        }
        Expr::ParamRef { .. } => None,
        // An integer or decimal value of each object, added (step 28d).
        Expr::LinkedSum { value, .. } => type_of(model, value),
        // The class at the far end (step 28d).
        Expr::Linked { end } | Expr::LinkedFrom { end, .. } => {
            let e = model
                .associations
                .iter()
                .flat_map(|a| &a.ends)
                .find(|e| &e.id == end)?;
            Some(T::ClassTypeRef {
                target: e.participant.clone(),
            })
        }
        Expr::DerivedRef { derived } => {
            let d = model
                .classes
                .iter()
                .flat_map(|c| &c.derived)
                .find(|d| &d.id == derived)?;
            type_of(model, &d.value)
        }
        Expr::Unary { op: U::Not, .. } => prim(P::Bool),
        Expr::Unary {
            op: U::Neg,
            operand,
        } => type_of(model, operand),
        Expr::Binary { op, lhs, rhs } => match op {
            B::Add | B::Sub | B::Mul => {
                let (l, r) = (type_of(model, lhs)?, type_of(model, rhs)?);
                let decimal = T::PrimTypeRef { prim: P::Decimal };
                Some(if l == decimal || r == decimal {
                    decimal
                } else {
                    l
                })
            }
            // The exact quotient is rounded only where a formula says so.
            B::Div => prim(P::Decimal),
            // A whole exponent keeps the base's type (step 57).
            B::Pow => match rhs.as_ref() {
                Expr::IntLit { value } if (0..=16).contains(value) => type_of(model, lhs),
                _ => prim(P::Decimal),
            },
            _ => prim(P::Bool),
        },
        Expr::Formula { body } => type_of(model, body),
        Expr::Apply {
            function,
            argument,
            others,
        } => {
            use crate::ir::Function as F;
            let args: Vec<&Expr> = std::iter::once(argument.as_ref()).chain(others).collect();
            match function {
                F::Floor | F::Ceiling => prim(P::Int),
                F::Abs | F::Min | F::Max => {
                    let decimal = T::PrimTypeRef { prim: P::Decimal };
                    let types: Vec<_> = args.iter().map(|a| type_of(model, a)).collect();
                    if types.iter().any(|t| t.as_ref() == Some(&decimal)) {
                        Some(decimal)
                    } else {
                        types.into_iter().next().flatten()
                    }
                }
                F::Sqrt | F::Exp | F::Ln | F::Sin | F::Cos | F::Tan => prim(P::Decimal),
            }
        }
        Expr::Choice { chosen, other, .. } => {
            type_of(model, chosen).or_else(|| type_of(model, other))
        }
        Expr::Invoke { operation, .. } => model
            .operations
            .iter()
            .find(|o| &o.id == operation)
            .map(|o| o.result.r#type.clone()),
    }
}

/// The type of an attribute's value as a condition reads it: a reference
/// (`reference to State`) reads as the identifier of the object it names;
/// following it is navigation through associations (roadmap, step 28d).
pub fn read_type(a: &crate::ir::Attribute) -> crate::ir::TypeRef {
    if a.kind == crate::ir::AttrKind::Ref {
        crate::ir::TypeRef::PrimTypeRef {
            prim: crate::ir::PrimType::Id,
        }
    } else {
        a.r#type.clone()
    }
}

/// Whether a text has a shape: the meaning of `starts with a capital letter`,
/// `starts with a lowercase letter` and `has only letters and digits`, as
/// `QedRules` defines it in Lean: ASCII letters and digits, like the names
/// of the language.
pub fn text_shape(shape: &crate::ir::TextShape, s: &str) -> bool {
    use crate::ir::TextShape as T;
    match shape {
        T::CapitalFirst => s.chars().next().is_some_and(|c| c.is_ascii_uppercase()),
        T::LowercaseFirst => s.chars().next().is_some_and(|c| c.is_ascii_lowercase()),
        T::LettersAndDigits => s.chars().all(|c| c.is_ascii_alphanumeric()),
        T::DigitFirst => s.chars().next().is_some_and(|c| c.is_ascii_digit()),
    }
}

/// The meaning of `the characters START to END of TEXT` (step 35e):
/// positions counted from 1, both included; those outside the text are
/// left out. As `QedRules.slice` defines it in Lean.
pub fn slice(s: &str, start: i64, end: i64) -> String {
    s.chars()
        .enumerate()
        .filter(|(k, _)| {
            let p = *k as i64 + 1;
            start <= p && p <= end
        })
        .map(|(_, c)| c)
        .collect()
}

/// The meaning of `the lowercase of TEXT` (step 35e): the capital letters
/// A to Z as lowercase letters, other characters unchanged.
pub fn lowercase(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// The far end named `name` of a two-ended association whose other end is
/// `class` or one of its superclasses (step 28d): what `the customer` reads
/// on an order.
pub fn far_end<'m>(
    model: &'m crate::ir::Model,
    class: &str,
    name: &str,
) -> Option<&'m crate::ir::AssociationEnd> {
    let mut kinds = vec![class.to_string()];
    while let Some(sup) = model
        .classes
        .iter()
        .find(|c| Some(&c.id) == kinds.last())
        .and_then(|c| c.superclass.clone())
    {
        if kinds.contains(&sup) {
            break;
        }
        kinds.push(sup);
    }
    // By its name first, then by another name of the end (step 37a).
    let find = |named: &dyn Fn(&crate::ir::AssociationEnd) -> bool| {
        model
            .associations
            .iter()
            .filter(|a| a.ends.len() == 2)
            .find_map(|a| {
                (0..2).find_map(|i| {
                    let (far, near) = (&a.ends[i], &a.ends[1 - i]);
                    (named(far) && kinds.contains(&near.participant)).then_some(far)
                })
            })
    };
    find(&|e| e.name == name).or_else(|| find(&|e| e.synonyms.iter().any(|s| s == name)))
}

/// Whether a value may be absent, so that `is present` applies to it: an
/// optional attribute, or an end of an association that may be empty
/// (step 28d).
pub fn is_optional(model: &crate::ir::Model, value: &crate::ir::Expr) -> bool {
    use crate::ir::Expr;
    match value {
        Expr::AttrRef { attr } | Expr::Member { attr, .. } => model
            .classes
            .iter()
            .flat_map(|c| &c.attrs)
            .find(|a| &a.id == attr)
            .is_some_and(|a| a.multiplicity.lower == 0 && a.multiplicity.upper == Some(1)),
        Expr::Linked { end } | Expr::LinkedFrom { end, .. } => model
            .associations
            .iter()
            .flat_map(|a| &a.ends)
            .find(|e| &e.id == end)
            .is_some_and(|e| e.multiplicity.lower == 0),
        _ => false,
    }
}
