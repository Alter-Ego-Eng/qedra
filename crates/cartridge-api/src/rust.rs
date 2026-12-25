//! Rust generation shared by every cartridge that writes Rust: the `self`
//! cartridge (qed's own crates, toward full self-hosting) and service
//! cartridges such as `rust-axum`.
//!
//! Generated Rust must be rustfmt-clean and deterministic, so expressions are
//! printed with the fewest parentheses Rust's precedence needs.

use qed_model::ir::Expr;
use qed_model::target::{Idiom, ValueKind};

use crate::CartridgeError;
use crate::procedure::{self, Operator, Value};
use crate::rust_layout::Doc;

pub use qed_mda::{plural, snake};

/// A field, variable or function name: `type` becomes `r#type`. Rust's
/// reserved words and their escape come from `model/targets/rust.tuml`.
pub fn ident(name: &str) -> String {
    crate::targets::escape(crate::targets::rust(), name)
}

/// The Rust type of a kind of value (`bool`, `i64`, `String`, `Decimal`),
/// as `model/targets/rust.tuml` writes it (`Values are written:`).
pub fn value_type(kind: ValueKind) -> String {
    crate::targets::spell(crate::targets::rust(), kind, "")
}

/// A list of `held` (`Vec<held>`), as the Rust target writes it.
pub fn list_of(held: &str) -> String {
    crate::targets::spell(crate::targets::rust(), ValueKind::Lists, held)
}

/// An optional `held` (`Option<held>`), as the Rust target writes it.
pub fn optional(held: &str) -> String {
    crate::targets::spell(crate::targets::rust(), ValueKind::OptionalValues, held)
}

/// A type or variant name in UpperCamelCase: `EUR` becomes `Eur`, `place`
/// becomes `Place`, `itemCount` becomes `ItemCount`.
pub fn pascal(name: &str) -> String {
    let all_upper = name.chars().all(|c| !c.is_ascii_lowercase());
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if i == 0 {
            out.push(c.to_ascii_uppercase());
        } else if all_upper {
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A Rust string literal.
pub fn string(text: &str) -> String {
    format!("{text:?}")
}

/// A Rust raw string literal, `r#"…"#`, with as many `#` as the text needs:
/// one more than follow any of its quotes, so no quote of the text ends it.
pub fn raw(text: &str) -> String {
    let run = |after: &str| after.chars().take_while(|&c| c == '#').count();
    let most = text.split('"').skip(1).map(run).max().unwrap_or(0);
    let hashes = "#".repeat(most + 1);
    format!("r{hashes}\"{text}\"{hashes}")
}

mod optional;
pub use optional::{GIVEN, Optional};
use optional::{Given, optional_operand};

/// Types of model expressions, as far as Rust generation needs them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Bool,
    Int,
    Decimal,
    Text,
    /// An instant in UTC (`moment`).
    Moment,
    /// A day of the calendar (`date`).
    Date,
    /// An enumeration, by its model id.
    Enum(String),
    /// An object, an element of a list of objects reached through an
    /// association (step 28d): borrowed, and read only by its fields.
    Object,
}

/// How the names in an expression are written in the generated code.
pub trait Scope {
    /// An attribute, by id: its Rust expression and type.
    fn attr(&self, id: &str) -> Option<(String, Ty)>;
    /// An event parameter, by name.
    fn param(&self, name: &str) -> Option<(String, Ty)>;
    /// An enumeration literal, by id: its Rust path and its enumeration's id.
    fn literal(&self, id: &str) -> Option<(String, String)>;
    /// A list attribute (`list of at most N ...`), by id: its Rust expression
    /// (a `Vec`) and the type of its elements.
    fn list(&self, _id: &str) -> Option<(String, Ty)> {
        None
    }
    /// An attribute's value before the event (`the X before the event`, in
    /// a postcondition), by id.
    fn before(&self, _id: &str) -> Option<(String, Ty)> {
        None
    }
    /// An operation that calls itself (step 35b), by id: the function that
    /// computes it and the type of its result.
    fn call(&self, _id: &str) -> Option<(String, Ty)> {
        None
    }
    /// An optional value (an attribute by id, a value of another object or
    /// that object, as [`procedure::optional_input`] names them).
    fn optional(&self, _input: &str) -> Option<Optional> {
        None
    }
}

/// The scope of a quantifier's condition: its element, named like a
/// parameter, then the enclosing scope.
struct Element<'s> {
    inner: &'s dyn Scope,
    var: &'s str,
    local: String,
    ty: Ty,
}

impl Scope for Element<'_> {
    fn attr(&self, id: &str) -> Option<(String, Ty)> {
        self.inner.attr(id)
    }
    fn param(&self, name: &str) -> Option<(String, Ty)> {
        if name == self.var {
            Some((self.local.clone(), self.ty.clone()))
        } else {
            self.inner.param(name)
        }
    }
    fn literal(&self, id: &str) -> Option<(String, String)> {
        self.inner.literal(id)
    }
    fn list(&self, id: &str) -> Option<(String, Ty)> {
        self.inner.list(id)
    }
    fn before(&self, id: &str) -> Option<(String, Ty)> {
        self.inner.before(id)
    }
    fn call(&self, id: &str) -> Option<(String, Ty)> {
        self.inner.call(id)
    }
    fn optional(&self, input: &str) -> Option<Optional> {
        self.inner.optional(input)
    }
}

/// A translated expression with its precedence (higher binds tighter).
struct Code {
    doc: Doc,
    ty: Ty,
    prec: u8,
}

/// An `if` expression: in parentheses as any operand.
const IF: u8 = 0;
const OR: u8 = 1;
const AND: u8 = 2;
const CMP: u8 = 3;
const ADD: u8 = 4;
const MUL: u8 = 5;
const UNARY: u8 = 6;
const ATOM: u8 = 7;

/// Translate a gate-checked model expression to Rust. Integers are `i64`,
/// decimals `rust_decimal::Decimal` (an integer meeting a decimal is
/// converted, as the gate's typing allows).
pub fn expr(element: &str, e: &Expr, scope: &dyn Scope) -> Result<(String, Ty), CartridgeError> {
    value(element, &procedure::lower(e), scope)
}

/// Translate a value of a procedure to Rust, as [`expr`] does.
pub fn value(element: &str, v: &Value, scope: &dyn Scope) -> Result<(String, Ty), CartridgeError> {
    let c = translate(element, v, scope)?;
    Ok((c.doc.flat(), c.ty))
}

/// [`expr`] as a tree, for [`crate::rust_layout`] to lay out as rustfmt
/// does.
pub fn expr_doc(element: &str, e: &Expr, scope: &dyn Scope) -> Result<(Doc, Ty), CartridgeError> {
    let c = translate(element, &procedure::lower(e), scope)?;
    Ok((c.doc, c.ty))
}

/// The Rust language model lists the idiom (step 20c): the printer writes
/// a construct natively only for the meaning its catalogue states.
pub fn idiom(element: &str, i: Idiom) -> Result<(), CartridgeError> {
    idiom_in(crate::targets::rust(), element, i)
}

fn idiom_in(
    target: &qed_model::target::Target,
    element: &str,
    i: Idiom,
) -> Result<(), CartridgeError> {
    if target.idioms.iter().any(|u| u.idiom == i) {
        Ok(())
    } else {
        Err(unsupported(
            element,
            format!(
                "the Rust language model lists no idiom \"{}\", and Rust targets have no emulation for it",
                qed_model::tuml::target::idiom_words(&i)
            ),
        ))
    }
}

fn unsupported(element: &str, reason: String) -> CartridgeError {
    CartridgeError::Unsupported {
        element: element.to_string(),
        reason,
    }
}

fn wrap(c: &Code, min: u8) -> Doc {
    if c.prec < min {
        Doc::wrap("(", c.doc.clone(), ")")
    } else {
        c.doc.clone()
    }
}

/// A text as `&str`: literals are already.
fn as_str(c: &Code) -> Doc {
    if matches!(&c.doc, Doc::Atom(t) if t.starts_with('"')) {
        c.doc.clone()
    } else {
        wrap(c, ATOM).method("as_str", vec![])
    }
}

fn as_decimal(c: Code) -> Code {
    if c.ty == Ty::Int {
        Code {
            doc: Doc::call("Decimal::from", vec![c.doc]),
            ty: Ty::Decimal,
            prec: ATOM,
        }
    } else {
        c
    }
}

/// `"-12.50"` as `Decimal::from_i128_with_scale(-1250, 2)`.
fn decimal_literal(element: &str, value: &str) -> Result<String, CartridgeError> {
    let (neg, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let all = format!("{int}{frac}");
    let ok = !int.is_empty() && all.chars().all(|c| c.is_ascii_digit()) && all.len() <= 28;
    if !ok {
        return Err(unsupported(element, format!("decimal literal {value:?}")));
    }
    let mantissa: i128 = all
        .parse()
        .map_err(|_| unsupported(element, format!("decimal literal {value:?}")))?;
    let sign = if neg { "-" } else { "" };
    Ok(format!(
        "Decimal::from_i128_with_scale({sign}{mantissa}, {})",
        frac.len()
    ))
}

fn translate(element: &str, e: &Value, scope: &dyn Scope) -> Result<Code, CartridgeError> {
    let atom = |text: String, ty: Ty| Code {
        doc: Doc::Atom(text),
        ty,
        prec: ATOM,
    };
    let node = |doc: Doc, ty: Ty| Code {
        doc,
        ty,
        prec: ATOM,
    };
    Ok(match e {
        Value::Truth { value } => atom(value.to_string(), Ty::Bool),
        Value::Constant { value } if *value < 0 => Code {
            doc: Doc::Atom(value.to_string()),
            ty: Ty::Int,
            prec: UNARY,
        },
        Value::Constant { value } => atom(int(*value), Ty::Int),
        Value::Fraction { value } => atom(decimal_literal(element, value)?, Ty::Decimal),
        Value::Text { value } => atom(string(value), Ty::Text),
        Value::Literal { literal } => {
            let (path, en) = scope
                .literal(literal)
                .ok_or_else(|| unsupported(element, format!("unknown literal {literal}")))?;
            atom(path, Ty::Enum(en))
        }
        Value::Field { attribute: attr } => {
            let (text, ty) = scope.attr(attr).ok_or_else(|| {
                unsupported(
                    element,
                    format!("{attr} cannot be used in a generated expression (optional, a list or a reference)"),
                )
            })?;
            atom(text, ty)
        }
        Value::Earlier { attribute: attr } => {
            let (text, ty) = scope.before(attr).ok_or_else(|| {
                unsupported(
                    element,
                    format!("{attr} before the event is read only in a postcondition"),
                )
            })?;
            atom(text, ty)
        }
        // Whether an optional value is given.
        Value::Name { name } if procedure::parse_presence_input(name).is_some() => {
            let (input, present) = procedure::parse_presence_input(name).expect("checked");
            let o = scope.optional(&input).ok_or_else(|| {
                unsupported(
                    element,
                    format!("whether {input} is present is not generated for this target"),
                )
            })?;
            let test = if present { "is_some" } else { "is_none" };
            node(Doc::atom(o.option).method(test, vec![]), Ty::Bool)
        }
        Value::Name { name } => {
            let (text, ty) = scope.param(name).ok_or_else(|| {
                if let Some((path, attr)) = procedure::parse_linked_input(name)
                    && scope.optional(name).is_some()
                {
                    let end = path.last().map_or("", |e| e.rsplit('.').next().unwrap_or(e));
                    unsupported(
                        element,
                        format!(
                            "{attr} of the {end}, which may be missing, is read only in a comparison (\"… is at least 18\") or with \"is present\""
                        ),
                    )
                } else if procedure::parse_linked_input(name).is_some() {
                    unsupported(
                        element,
                        format!(
                            "{name}: a text or a value of an enumeration that may be absent, of an object that may be missing, is not read by this target: test \"is present\" on the object and compare a value that is always given"
                        ),
                    )
                } else {
                    unsupported(element, format!("unknown parameter {name}"))
                }
            })?;
            atom(text, ty)
        }
        Value::Apply {
            operation,
            arguments,
        } => {
            let (function, ty) = scope.call(operation).ok_or_else(|| {
                unsupported(
                    element,
                    format!("{operation} calls itself, which this target does not compute"),
                )
            })?;
            let args = arguments
                .iter()
                .map(|a| translate(element, a, scope).map(|c| c.doc))
                .collect::<Result<Vec<_>, _>>()?;
            node(Doc::call(function, args), ty)
        }
        Value::Count { list } | Value::Total { list } => {
            let (text, ty) = scope
                .list(list)
                .ok_or_else(|| unsupported(element, format!("{list} is not a stored list")))?;
            if matches!(e, Value::Count { .. }) {
                // Lists hold at most a few values (`list of at most N`).
                node(
                    Doc::wrap(
                        "(",
                        Doc::atom(text).method("len", vec![]),
                        format!(" as {})", value_type(ValueKind::Integers)),
                    ),
                    Ty::Int,
                )
            } else {
                idiom(element, Idiom::IteratorSums)?;
                let sum = value_type(match ty {
                    Ty::Decimal => ValueKind::Decimals,
                    _ => ValueKind::Integers,
                });
                node(
                    Doc::atom(text)
                        .method("iter", vec![])
                        .method(format!("sum::<{sum}>"), vec![]),
                    ty,
                )
            }
        }
        // The gate proved the list is not empty where this is read (rule
        // R.ListEnd).
        Value::Item { list, last } => {
            let (text, ty) = scope
                .list(list)
                .ok_or_else(|| unsupported(element, format!("{list} is not a stored list")))?;
            node(
                Doc::atom(text)
                    .method(if *last { "last" } else { "first" }, vec![])
                    .method("cloned", vec![])
                    .method("expect", vec![Doc::atom("\"not empty: rule R.ListEnd\"")]),
                ty,
            )
        }
        Value::Pick {
            list,
            largest,
            empty,
        } => {
            let (text, _) = scope
                .list(list)
                .ok_or_else(|| unsupported(element, format!("{list} is not a stored list")))?;
            let which = if *largest { "max" } else { "min" };
            node(
                Doc::atom(text)
                    .method("iter", vec![])
                    .method("copied", vec![])
                    .method(which, vec![])
                    .method("unwrap_or", vec![Doc::atom(int(*empty))]),
                Ty::Int,
            )
        }
        Value::Length { text } => {
            let c = translate(element, text, scope)?;
            node(
                Doc::wrap(
                    "(",
                    wrap(&c, ATOM)
                        .method("chars", vec![])
                        .method("count", vec![]),
                    format!(" as {})", value_type(ValueKind::Integers)),
                ),
                Ty::Int,
            )
        }
        Value::Contains { text, part } => {
            let t = translate(element, text, scope)?;
            let p = translate(element, part, scope)?;
            node(
                wrap(&t, ATOM).method("contains", vec![as_str(&p)]),
                Ty::Bool,
            )
        }
        Value::Choice {
            condition,
            chosen,
            other,
        } => {
            let k = translate(element, condition, scope)?;
            let a = translate(element, chosen, scope)?;
            let b = translate(element, other, scope)?;
            if a.ty != b.ty {
                return Err(unsupported(
                    element,
                    "a choice between values of two types".to_string(),
                ));
            }
            // A branch that reads the end of a list runs only when chosen:
            // the list may be empty otherwise (rule R.ListEnd).
            let item = |v: &Value| crate::procedure::any(v, &|y| matches!(y, Value::Item { .. }));
            if item(chosen) || item(other) {
                return Ok(Code {
                    doc: Doc::if_else(k.doc, a.doc, Some(b.doc)),
                    ty: a.ty,
                    prec: IF,
                });
            }
            // An `if` expression binds loosest: in parentheses as an operand.
            idiom(element, Idiom::Selections)?;
            node(
                Doc::call(
                    "core::hint::select_unpredictable",
                    vec![k.doc, a.doc, b.doc],
                ),
                a.ty,
            )
        }
        Value::Element { .. } | Value::Loop { .. } => {
            return Err(unsupported(
                element,
                "Rust targets read lists with iterators: they are not unrolled or written as loops"
                    .to_string(),
            ));
        }
        // A sum over a list: the iterator's sum of the value of each element.
        Value::Accumulate {
            variable: var,
            list,
            value,
            ..
        } => {
            idiom(element, Idiom::IteratorQuantifiers)?;
            let (text, ty) = scope
                .list(list)
                .ok_or_else(|| unsupported(element, format!("{list} is not a stored list")))?;
            let local = ident(&snake(var));
            let inner = Element {
                inner: scope,
                var,
                local: local.clone(),
                ty: ty.clone(),
            };
            let b = translate(element, value, &inner)?;
            // Decimals only over the objects of an association (step 28d).
            let sum = match b.ty {
                Ty::Int => "sum::<i64>",
                Ty::Decimal => "sum::<Decimal>",
                _ => {
                    return Err(unsupported(
                        element,
                        "a sum of values that are not numbers".to_string(),
                    ));
                }
            };
            let pattern = if matches!(ty, Ty::Text | Ty::Object) {
                local
            } else {
                format!("&{local}")
            };
            // The element itself: summed directly (clippy's `map_clone`).
            if matches!(value.as_ref(), Value::Name { name } if name == var) {
                return Ok(node(
                    Doc::atom(text)
                        .method("iter", vec![])
                        .method("sum::<i64>", vec![]),
                    Ty::Int,
                ));
            }
            node(
                Doc::atom(text)
                    .method("iter", vec![])
                    .method("map", vec![Doc::closure(format!("|{pattern}|"), b.doc)])
                    .method(sum, vec![]),
                b.ty,
            )
        }
        // A value computed in rounds: a block with a bounded loop.
        Value::Repeat {
            var,
            start,
            step,
            stop,
            rounds,
            ..
        } => {
            let s = translate(element, start, scope)?;
            let local = ident(&snake(var));
            let inner = Element {
                inner: scope,
                var,
                local: local.clone(),
                ty: Ty::Int,
            };
            let u = translate(element, stop, &inner)?;
            let t = translate(element, step, &inner)?;
            node(
                Doc::Repeat {
                    var: local,
                    start: Box::new(s.doc),
                    rounds: rounds.to_string(),
                    stop: Box::new(u.doc),
                    step: Box::new(t.doc),
                },
                Ty::Int,
            )
        }
        Value::Exists {
            variable: var,
            list,
            condition: body,
        }
        | Value::ForAll {
            variable: var,
            list,
            condition: body,
        } => {
            idiom(element, Idiom::IteratorQuantifiers)?;
            let (text, ty) = scope
                .list(list)
                .ok_or_else(|| unsupported(element, format!("{list} is not a stored list")))?;
            let local = ident(&snake(var));
            let inner = Element {
                inner: scope,
                var,
                local: local.clone(),
                ty: ty.clone(),
            };
            let b = translate(element, body, &inner)?;
            // Texts and objects are borrowed; other values are copied.
            let pattern = if matches!(ty, Ty::Text | Ty::Object) {
                local
            } else {
                format!("&{local}")
            };
            let quantifier = if matches!(e, Value::Exists { .. }) {
                "any"
            } else {
                "all"
            };
            node(
                Doc::atom(text).method("iter", vec![]).method(
                    quantifier,
                    vec![Doc::closure(format!("|{pattern}|"), b.doc)],
                ),
                Ty::Bool,
            )
        }
        Value::Unary {
            operator: op,
            operand,
        } => {
            let c = translate(element, operand, scope)?;
            let sym = match op {
                Operator::Not => "!",
                Operator::Neg => "-",
                _ => return Err(unsupported(element, format!("{op:?} on one value"))),
            };
            Code {
                doc: Doc::wrap(sym, wrap(&c, UNARY), ""),
                ty: c.ty,
                prec: UNARY,
            }
        }
        // `x + 0`, `x - 0`, `x * 1`: left by expanding a call with such an
        // argument; written as `x` (clippy's `identity_op`).
        Value::Binary {
            operator: Operator::Add | Operator::Sub,
            left: lhs,
            right: rhs,
        } if matches!(rhs.as_ref(), Value::Constant { value: 0 }) => {
            translate(element, lhs, scope)?
        }
        Value::Binary {
            operator: Operator::Mul,
            left: lhs,
            right: rhs,
        } if matches!(rhs.as_ref(), Value::Constant { value: 1 }) => {
            translate(element, lhs, scope)?
        }
        // A comparison with an optional value holds when it is given and
        // compares so: `self.age.is_some_and(|given| given >= 18)`.
        Value::Binary {
            operator:
                op @ (Operator::Eq
                | Operator::Ne
                | Operator::Lt
                | Operator::Le
                | Operator::Gt
                | Operator::Ge),
            left: lhs,
            right: rhs,
        } if optional_operand(lhs, scope).is_some() || optional_operand(rhs, scope).is_some() => {
            let (input, o) = match (optional_operand(lhs, scope), optional_operand(rhs, scope)) {
                (Some(_), Some(_)) => {
                    return Err(unsupported(
                        element,
                        "a comparison of two optional values (compare one of them after \"is present\")"
                            .to_string(),
                    ));
                }
                (Some(x), None) | (None, Some(x)) => x,
                (None, None) => unreachable!("matched"),
            };
            let inner = Given {
                inner: scope,
                input: &input,
                given: o.given(),
                ty: o.ty.clone(),
            };
            let body = translate(
                element,
                &Value::Binary {
                    operator: op.clone(),
                    left: lhs.clone(),
                    right: rhs.clone(),
                },
                &inner,
            )?;
            node(
                o.tested().method(
                    "is_some_and",
                    vec![Doc::closure(format!("|{GIVEN}|"), body.doc)],
                ),
                Ty::Bool,
            )
        }
        // `x == true` is `x`, `x == false` is `!x` (clippy's
        // `bool_comparison`).
        Value::Binary {
            operator: op @ (Operator::Eq | Operator::Ne),
            left: lhs,
            right: rhs,
        } if matches!(rhs.as_ref(), Value::Truth { .. })
            || matches!(lhs.as_ref(), Value::Truth { .. }) =>
        {
            let (value, other) = match (lhs.as_ref(), rhs.as_ref()) {
                (_, Value::Truth { value }) => (*value, lhs),
                (Value::Truth { value }, _) => (*value, rhs),
                _ => unreachable!("matched"),
            };
            let c = translate(element, other, scope)?;
            if value == matches!(op, Operator::Eq) {
                c
            } else {
                Code {
                    doc: Doc::wrap("!", wrap(&c, UNARY), ""),
                    ty: Ty::Bool,
                    prec: UNARY,
                }
            }
        }
        Value::Binary {
            operator: op,
            left: lhs,
            right: rhs,
        } => {
            let mut l = translate(element, lhs, scope)?;
            let mut r = translate(element, rhs, scope)?;
            let numeric = |t: &Ty| matches!(t, Ty::Int | Ty::Decimal);
            if numeric(&l.ty) && numeric(&r.ty) && l.ty != r.ty {
                l = as_decimal(l);
                r = as_decimal(r);
            }
            let (sym, prec, ty) = match op {
                Operator::Or => ("||", OR, Ty::Bool),
                Operator::And => ("&&", AND, Ty::Bool),
                Operator::Eq => ("==", CMP, Ty::Bool),
                Operator::Ne => ("!=", CMP, Ty::Bool),
                Operator::Lt => ("<", CMP, Ty::Bool),
                Operator::Le => ("<=", CMP, Ty::Bool),
                Operator::Gt => (">", CMP, Ty::Bool),
                Operator::Ge => (">=", CMP, Ty::Bool),
                Operator::Add => ("+", ADD, l.ty.clone()),
                Operator::Sub => ("-", ADD, l.ty.clone()),
                Operator::Mul => ("*", MUL, l.ty.clone()),
                Operator::Not | Operator::Neg => {
                    return Err(unsupported(element, format!("{op:?} on two values")));
                }
            };
            // Left-associative operators; comparisons do not chain in Rust.
            let left_min = if prec == CMP { CMP + 1 } else { prec };
            // A block on the left is in parentheses: at the start of a
            // line it would be a statement.
            let left = if crate::rust_layout::starts_with_block(&l.doc) {
                Doc::wrap("(", l.doc.clone(), ")")
            } else {
                wrap(&l, left_min)
            };
            Code {
                doc: Doc::binary(sym, left, wrap(&r, prec + 1)),
                ty,
                prec,
            }
        }
    })
}

/// An integer literal as clippy (pedantic) asks: from six digits on, its
/// digits grouped by three (`240_000`), as `rustfmt` leaves them.
pub fn int(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let sign = if v < 0 { "-" } else { "" };
    if digits.len() < 6 {
        return format!("{sign}{digits}");
    }
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('_');
        }
        out.push(c);
    }
    format!("{sign}{out}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iterators_are_written_only_as_the_catalogue_says() {
        let rust = crate::targets::rust();
        assert!(idiom_in(rust, "x", Idiom::IteratorQuantifiers).is_ok());
        assert!(idiom_in(rust, "x", Idiom::IteratorSums).is_ok());
        let mut bare = rust.clone();
        bare.idioms.clear();
        let e = idiom_in(&bare, "Pump.rule", Idiom::IteratorSums).unwrap_err();
        assert!(
            e.to_string()
                .contains("lists no idiom \"sums as iterators\""),
            "{e}"
        );
    }
    use qed_model::ir::{BinaryOp, UnaryOp};

    struct S;
    impl Scope for S {
        fn attr(&self, id: &str) -> Option<(String, Ty)> {
            match id {
                "A.total" => Some(("self.total".into(), Ty::Decimal)),
                "A.count" => Some(("self.count".into(), Ty::Int)),
                _ => None,
            }
        }
        fn param(&self, name: &str) -> Option<(String, Ty)> {
            (name == "amount").then(|| ("amount".into(), Ty::Decimal))
        }
        fn literal(&self, _: &str) -> Option<(String, String)> {
            None
        }
    }

    fn attr(id: &str) -> Box<Expr> {
        Box::new(Expr::AttrRef { attr: id.into() })
    }
    fn bin(op: BinaryOp, lhs: Box<Expr>, rhs: Box<Expr>) -> Box<Expr> {
        Box::new(Expr::Binary { op, lhs, rhs })
    }

    struct L;
    impl Scope for L {
        fn attr(&self, id: &str) -> Option<(String, Ty)> {
            (id == "A.name").then(|| ("self.name".into(), Ty::Text))
        }
        fn param(&self, name: &str) -> Option<(String, Ty)> {
            (name == "limit").then(|| ("limit".into(), Ty::Int))
        }
        fn literal(&self, _: &str) -> Option<(String, String)> {
            None
        }
        fn list(&self, id: &str) -> Option<(String, Ty)> {
            match id {
                "A.xs" => Some(("self.xs".into(), Ty::Int)),
                "A.tags" => Some(("self.tags".into(), Ty::Text)),
                _ => None,
            }
        }
    }

    #[test]
    fn lists_and_texts() {
        let x = |e: Expr| expr("A", &e, &L).unwrap().0;
        let p = |n: &str| Box::new(Expr::ParamRef { name: n.into() });
        assert_eq!(
            x(Expr::Count {
                list: "A.xs".into()
            }),
            "(self.xs.len() as i64)"
        );
        assert_eq!(
            x(Expr::Sum {
                list: "A.xs".into()
            }),
            "self.xs.iter().sum::<i64>()"
        );
        assert_eq!(
            x(Expr::Exists {
                var: "x".into(),
                list: "A.xs".into(),
                body: bin(BinaryOp::Gt, p("x"), p("limit")),
            }),
            "self.xs.iter().any(|&x| x > limit)"
        );
        assert_eq!(
            x(Expr::ForAll {
                var: "tag".into(),
                list: "A.tags".into(),
                body: Box::new(Expr::Contains {
                    text: p("tag"),
                    part: Box::new(Expr::StringLit { value: "a".into() }),
                }),
            }),
            "self.tags.iter().all(|tag| tag.contains(\"a\"))"
        );
        assert_eq!(
            x(Expr::Length {
                text: attr("A.name")
            }),
            "(self.name.chars().count() as i64)"
        );
    }

    #[test]
    fn names() {
        assert_eq!(ident("type"), "r#type");
        assert_eq!(pascal("EUR"), "Eur");
        assert_eq!(pascal("place"), "Place");
        assert_eq!(pascal("itemCount"), "ItemCount");
        assert_eq!(string("a\"b"), "\"a\\\"b\"");
    }

    #[test]
    fn precedence_and_numbers() {
        // (count + 1) * total >= 0 and not (count = 2)
        let e = bin(
            BinaryOp::And,
            bin(
                BinaryOp::Ge,
                bin(
                    BinaryOp::Mul,
                    bin(
                        BinaryOp::Add,
                        attr("A.count"),
                        Box::new(Expr::IntLit { value: 1 }),
                    ),
                    attr("A.total"),
                ),
                Box::new(Expr::DecimalLit {
                    value: "-0.50".into(),
                }),
            ),
            Box::new(Expr::Unary {
                op: UnaryOp::Not,
                operand: bin(
                    BinaryOp::Eq,
                    attr("A.count"),
                    Box::new(Expr::IntLit { value: 2 }),
                ),
            }),
        );
        let (text, ty) = expr("x", &e, &S).unwrap();
        assert_eq!(ty, Ty::Bool);
        assert_eq!(
            text,
            "Decimal::from(self.count + 1) * self.total >= Decimal::from_i128_with_scale(-50, 2) && !(self.count == 2)"
        );
        let e = bin(
            BinaryOp::Sub,
            attr("A.count"),
            bin(BinaryOp::Sub, attr("A.count"), attr("A.count")),
        );
        assert_eq!(
            expr("x", &e, &S).unwrap().0,
            "self.count - (self.count - self.count)"
        );
        let e = bin(
            BinaryOp::Eq,
            Box::new(Expr::ParamRef {
                name: "amount".into(),
            }),
            attr("A.total"),
        );
        assert_eq!(expr("x", &e, &S).unwrap().0, "amount == self.total");
        assert!(expr("x", &attr("A.missing"), &S).is_err());
    }
}

#[cfg(test)]
mod raw_tests {
    use super::raw;

    #[test]
    fn a_raw_string_outlasts_every_quote_of_its_text() {
        assert_eq!(raw("SELECT \"id\""), "r#\"SELECT \"id\"\"#");
        assert_eq!(raw("x\"#; f()"), "r##\"x\"#; f()\"##");
        assert_eq!(raw("\"##\"#"), "r###\"\"##\"#\"###");
    }
}
