//! `qed import --ocl`: OCL constraints on a model, read back into qed.
//!
//! OCL constrains a structure that it does not declare, so the import needs
//! the model. It reads the subset that `qed export --ocl` writes:
//! - invariants, as rules and attribute ranges;
//! - initial values;
//! - parameter ranges;
//! - each event's postcondition, as its transitions.
//!
//! It gives a qed patch, which `qed apply` then checks through the gate. A
//! construct outside qed's two-valued subset is refused, with its line and
//! the reason. Operation contracts are compared with the model's: they are
//! changed in qed, never imported.

use qed_model::ir::{
    Assignment, BinaryOp, Call, Class, Event, Expr, Invariant, ListOp, ListUpdate, Model,
    Parameter, PrimType, Range, Transition, TypeRef, UnaryOp,
};
use qed_model::patches::{Operation, Patch};
use qed_model::tuml;
use qed_model::tuml::names::words;

use crate::export::{export, rule_name};
use crate::syntax::{self, Constraint, X};

mod events;
use events::*;

/// The result of an import: a patch (none when the OCL agrees with the
/// model) and what was left as it is.
#[derive(Debug)]
pub struct Imported {
    pub patch: Option<String>,
    pub notes: Vec<String>,
}

/// Whether attributes are read now (invariants, conditions of rules) or
/// before the event (`@pre`, in an event's postcondition).
#[derive(Clone, Copy, PartialEq)]
enum When {
    Now,
    Before,
    /// A transition's postcondition: `self.x` after the event, `self.x@pre`
    /// before it.
    After,
}

struct Scope<'a> {
    model: &'a Model,
    class: Option<&'a Class>,
    params: Vec<String>,
    vars: Vec<String>,
    /// The class of each variable over a list of objects.
    classes: Vec<(String, String)>,
    when: When,
    line: u32,
}

impl<'a> Scope<'a> {
    fn refuse<A>(&self, what: impl Into<String>) -> Result<A, String> {
        Err(format!("line {}: {}", self.line, what.into()))
    }

    fn attr(&self, name: &str) -> Result<&qed_model::ir::Attribute, String> {
        self.class
            .and_then(|c| {
                c.attributes_named(name)
                    .and_then(|found| found.first().copied())
            })
            .ok_or_else(|| {
                format!(
                    "line {}: {} has no attribute {name}",
                    self.line,
                    self.class.map_or("the model", |c| c.name.as_str())
                )
            })
    }

    fn check_when(&self, pre: bool, name: &str) -> Result<(), String> {
        match (self.when, pre) {
            (When::Now, true) => {
                self.refuse(format!("{name}@pre: values from before an event exist only in an event's postcondition"))
            }
            (When::After, _) => Ok(()),
            (When::Before, false) => self.refuse(format!(
                "{name}: in an event's postcondition, conditions and new values read the values from before the event ({name}@pre)"
            )),
            _ => Ok(()),
        }
    }

    /// A list attribute, as `self.l` (with `@pre` as required).
    /// The class of an object: an element of a list of objects, or an
    /// attribute of a class type (not a reference).
    fn object_class(&self, object: &Expr) -> Option<String> {
        match object {
            Expr::Linked { .. } | Expr::LinkedFrom { .. } => {
                match qed_model::expr::type_of(self.model, object) {
                    Some(qed_model::ir::TypeRef::ClassTypeRef { target }) => Some(target),
                    _ => None,
                }
            }
            Expr::ParamRef { name: v } => self
                .classes
                .iter()
                .rev()
                .find(|(n, _)| n == v)
                .map(|(_, c)| c.clone()),
            Expr::AttrRef { attr } | Expr::Member { attr, .. } => self
                .model
                .classes
                .iter()
                .flat_map(|c| &c.attrs)
                .find(|a| &a.id == attr)
                .filter(|a| a.kind == qed_model::ir::AttrKind::Value)
                .and_then(|a| match &a.r#type {
                    qed_model::ir::TypeRef::ClassTypeRef { target } => Some(target.clone()),
                    _ => None,
                }),
            _ => None,
        }
    }

    /// An attribute of a class or of one of its superclasses.
    fn class_attr(&self, class: &str, name: &str) -> Option<&'a qed_model::ir::Attribute> {
        let model: &'a Model = self.model;
        let mut cur = model.classes.iter().find(|c| c.id == class);
        while let Some(c) = cur {
            if let Some(a) = c
                .attributes_named(name)
                .and_then(|found| found.first().copied())
            {
                return Some(a);
            }
            cur = c
                .superclass
                .as_ref()
                .and_then(|s| model.classes.iter().find(|x| &x.id == s));
        }
        None
    }

    /// `self.orders`: the far end of an association holding a list, with
    /// its class, when no attribute has that name (step 28d).
    fn list_end(&self, x: &X) -> Option<(String, String)> {
        let X::Prop(s, name, _) = x else { return None };
        if **s != X::SelfRef || self.attr(name).is_ok() {
            return None;
        }
        let c = self.class?;
        qed_model::expr::far_end(self.model, &c.id, name)
            .filter(|e| e.multiplicity.upper != Some(1))
            .map(|e| (e.id.clone(), e.participant.clone()))
    }

    fn list(&self, x: &X) -> Result<String, String> {
        match x {
            X::Prop(s, name, pre) if **s == X::SelfRef => {
                self.check_when(*pre, name)?;
                let a = self.attr(name)?;
                if a.multiplicity.upper == Some(1) {
                    return self.refuse(format!("{name} is a single value, not a list"));
                }
                Ok(a.id.clone())
            }
            X::Call(_, f, _, _) if f == "allInstances" => self.refuse(
                "allInstances() is outside qed's conditions: a rule speaks of one object (lookups exist in transformations)",
            ),
            X::Collection(k, _) => self.refuse(format!(
                "{k}{{…}}: collection literals are outside qed's conditions"
            )),
            _ => self.refuse("collection operations apply to a list attribute (self.name)"),
        }
    }

    /// An argument of an operation: a value, or a whole list attribute.
    fn arg(&self, x: &X) -> Result<Expr, String> {
        match x {
            X::Prop(s, name, pre) if **s == X::SelfRef => {
                self.check_when(*pre, name)?;
                Ok(Expr::AttrRef {
                    attr: self.attr(name)?.id.clone(),
                })
            }
            other => self.expr(other),
        }
    }

    fn expr(&self, x: &X) -> Result<Expr, String> {
        Ok(match x {
            X::Int(n) => Expr::IntLit { value: *n },
            X::Real(r) => Expr::DecimalLit { value: r.clone() },
            X::Str(s) => Expr::StringLit { value: s.clone() },
            X::Bool(b) => Expr::BoolLit { value: *b },
            X::Undefined(w) => {
                return self.refuse(format!(
                    "{w}: qed's subset of OCL is two-valued (true or false); nothing is null or invalid"
                ));
            }
            X::SelfRef => return self.refuse("self alone is not a value in qed"),
            X::Name(n) => {
                if self.vars.contains(n) || self.params.contains(n) {
                    Expr::ParamRef { name: n.clone() }
                } else if self
                    .class
                    .is_some_and(|c| c.attrs.iter().any(|a| &a.name == n))
                {
                    self.check_when(false, n)?;
                    let a = self.attr(n)?;
                    if a.multiplicity.upper != Some(1) {
                        return self.refuse(format!(
                            "{n} is a list: read it with ->size(), ->sum(), ->max(), ->min(), ->exists or ->forAll"
                        ));
                    }
                    Expr::AttrRef { attr: a.id.clone() }
                } else {
                    return self.refuse(format!(
                        "{n} is not an attribute, a parameter or a variable"
                    ));
                }
            }
            X::Path(p) if p.len() == 2 => {
                let e = self
                    .model
                    .enums
                    .iter()
                    .find(|e| e.name == p[0])
                    .ok_or_else(|| format!("line {}: no enumeration {}", self.line, p[0]))?;
                let l =
                    e.literals.iter().find(|l| l.name == p[1]).ok_or_else(|| {
                        format!("line {}: {} has no value {}", self.line, p[0], p[1])
                    })?;
                Expr::EnumLit {
                    literal: l.id.clone(),
                }
            }
            X::Path(p) => return self.refuse(format!("{} is not a value of qed", p.join("::"))),
            X::Prop(s, name, pre) if **s == X::SelfRef => {
                self.check_when(*pre, name)?;
                if self.attr(name).is_err()
                    && let Some(d) = self
                        .class
                        .and_then(|c| c.derived.iter().find(|d| &d.name == name))
                {
                    // `@pre` in a condition or a new value (`When::Before`) is
                    // the value before the event, which is what `DerivedRef`
                    // reads there; a postcondition has no form for it.
                    if *pre && self.when == When::After {
                        return self.refuse(format!(
                            "{name}@pre: {name} is a derived value; in a postcondition, read the values it is computed from before the event"
                        ));
                    }
                    return Ok(Expr::DerivedRef {
                        derived: d.id.clone(),
                    });
                }
                // `self.customer`: the far end of an association (step 28d).
                if self.attr(name).is_err()
                    && let Some(c) = self.class
                    && let Some(end) = qed_model::expr::far_end(self.model, &c.id, name)
                    && end.multiplicity.upper == Some(1)
                {
                    return Ok(Expr::Linked {
                        end: end.id.clone(),
                    });
                }
                let a = self.attr(name)?;
                if a.multiplicity.upper != Some(1) {
                    return self.refuse(format!(
                        "{name} is a list: read it with ->size(), ->sum(), ->max(), ->min(), ->exists or ->forAll"
                    ));
                }
                if *pre && self.when == When::After {
                    Expr::Before { attr: a.id.clone() }
                } else {
                    Expr::AttrRef { attr: a.id.clone() }
                }
            }
            X::Prop(obj, name, false) if !matches!(**obj, X::SelfRef) => {
                // `t.source`: an attribute of an element of a list of objects
                // (navigation down through containment).
                let object = self.expr(obj)?;
                let Some(class) = self.object_class(&object) else {
                    return self.refuse(format!(".{name}: the value before it is not an object"));
                };
                if self.class_attr(&class, name).is_none()
                    && let Some(end) = qed_model::expr::far_end(self.model, &class, name)
                    && end.multiplicity.upper == Some(1)
                {
                    return Ok(Expr::LinkedFrom {
                        object: Box::new(object),
                        end: end.id.clone(),
                    });
                }
                let Some(a) = self
                    .class_attr(&class, name)
                    .filter(|a| a.multiplicity.upper == Some(1))
                else {
                    return self.refuse(format!("{class} has no single attribute {name}"));
                };
                Expr::Member {
                    object: Box::new(object),
                    attr: a.id.clone(),
                }
            }
            X::Prop(_, name, _) => {
                return self.refuse(format!(
                    ".{name}: navigation beyond self's attributes is outside qed's subset (associations are not navigated in conditions)"
                ));
            }
            X::Call(t, op, args, _) => match (op.as_str(), args.as_slice()) {
                ("size", []) => Expr::Length {
                    text: Box::new(self.expr(t)?),
                },
                ("indexOf", _) => {
                    return self
                        .refuse("indexOf is read only as t.indexOf(u) > 0, qed's \"contains\"");
                }
                ("oclIsUndefined" | "oclIsInvalid", _) => {
                    return self.refuse(format!(
                        "{op}: qed's subset of OCL is two-valued; nothing is undefined"
                    ));
                }
                ("oclIsInState", _) => {
                    return self.refuse(
                        "oclIsInState is read only in an event's postcondition, in the shape qed exports",
                    );
                }
                _ => return self.refuse(format!(".{op}() is outside qed's subset of OCL")),
            },
            X::Arrow(l, op, var, args) => match (op.as_str(), var, args.as_slice()) {
                // `self.upper->isEmpty()`: an optional value seen as a set of
                // zero or one value.
                ("isEmpty" | "notEmpty", None, []) => {
                    let value = self.expr(l)?;
                    let optional = qed_model::expr::is_optional(self.model, &value);
                    if !optional {
                        return self.refuse(format!(
                            "->{op}() applies to an optional value here (lists have ->size())"
                        ));
                    }
                    Expr::Presence {
                        value: Box::new(value),
                        present: op == "notEmpty",
                    }
                }
                ("size", None, []) => match self.list_end(l) {
                    Some((end, _)) => Expr::LinkedCount { end },
                    None => Expr::Count {
                        list: self.list(l)?,
                    },
                },
                // `self.orders->collect(o | o.total)->sum()`: a sum over the
                // objects of an end (step 28d).
                ("sum", None, []) if matches!(&**l, X::Arrow(_, c, Some(_), b) if c == "collect" && b.len() == 1) =>
                {
                    let X::Arrow(objects, _, Some(v), b) = &**l else {
                        unreachable!("matched")
                    };
                    let Some((end, class)) = self.list_end(objects) else {
                        return self.refuse(
                            "->collect(…)->sum() adds a value of the objects of an association end"
                                .to_string(),
                        );
                    };
                    if self.params.contains(v)
                        || self
                            .class
                            .is_some_and(|c| c.attrs.iter().any(|a| &a.name == v))
                    {
                        return self.refuse(format!(
                            "the variable {v} has the name of an attribute or parameter"
                        ));
                    }
                    let mut inner = Scope {
                        model: self.model,
                        class: self.class,
                        params: self.params.clone(),
                        vars: self.vars.clone(),
                        classes: self.classes.clone(),
                        when: self.when,
                        line: self.line,
                    };
                    inner.vars.push(v.clone());
                    inner.classes.push((v.clone(), class));
                    Expr::LinkedSum {
                        var: v.clone(),
                        end,
                        value: Box::new(inner.expr(&b[0])?),
                    }
                }
                ("sum", None, []) => Expr::Sum {
                    list: self.list(l)?,
                },
                ("max" | "min", None, []) => {
                    let list = self.list(l)?;
                    let a = self.attr(list.rsplit('.').next().unwrap_or(&list))?;
                    let Some(r) = &a.range else {
                        return self.refuse(format!(
                            "->{op}() reads a list of integers with a range: {list} has none"
                        ));
                    };
                    let largest = op == "max";
                    Expr::Extreme {
                        list,
                        extremum: if largest {
                            qed_model::ir::Extremum::Largest
                        } else {
                            qed_model::ir::Extremum::Smallest
                        },
                        empty: if largest { r.min } else { r.max },
                    }
                }
                ("first" | "last", None, []) => Expr::EndOf {
                    list: self.list(l)?,
                    which: if op == "first" {
                        qed_model::ir::ListEnd::First
                    } else {
                        qed_model::ir::ListEnd::Last
                    },
                },
                ("exists" | "forAll", Some(v), [body]) => {
                    if self.params.contains(v)
                        || self
                            .class
                            .is_some_and(|c| c.attrs.iter().any(|a| &a.name == v))
                    {
                        return self.refuse(format!(
                            "the variable {v} has the name of an attribute or parameter"
                        ));
                    }
                    // `self.orders->forAll(o | …)`: the objects of an end.
                    if let Some((end, class)) = self.list_end(l) {
                        let mut inner = Scope {
                            model: self.model,
                            class: self.class,
                            params: self.params.clone(),
                            vars: self.vars.clone(),
                            classes: self.classes.clone(),
                            when: self.when,
                            line: self.line,
                        };
                        inner.vars.push(v.clone());
                        inner.classes.push((v.clone(), class));
                        return Ok(Expr::LinkedEach {
                            all: op == "forAll",
                            var: v.clone(),
                            end,
                            body: Box::new(inner.expr(body)?),
                        });
                    }
                    // `a.ends->forAll(e | …)`: a list of another object.
                    let (list, object) = match &**l {
                        X::Prop(obj, name, false) if !matches!(**obj, X::SelfRef) => {
                            let object = self.expr(obj)?;
                            let Some(class) = self.object_class(&object) else {
                                return self.refuse(format!(
                                    ".{name}: the value before it is not an object"
                                ));
                            };
                            let Some(a) = self
                                .class_attr(&class, name)
                                .filter(|a| a.multiplicity.upper != Some(1))
                            else {
                                return self.refuse(format!("{class} has no list {name}"));
                            };
                            (a.id.clone(), Some(object))
                        }
                        _ => (self.list(l)?, None),
                    };
                    let mut inner = Scope {
                        model: self.model,
                        class: self.class,
                        params: self.params.clone(),
                        vars: self.vars.clone(),
                        classes: self.classes.clone(),
                        when: self.when,
                        line: self.line,
                    };
                    inner.vars.push(v.clone());
                    if let Some(qed_model::ir::TypeRef::ClassTypeRef { target }) = self
                        .model
                        .classes
                        .iter()
                        .flat_map(|c| &c.attrs)
                        .find(|a| a.id == list && a.kind == qed_model::ir::AttrKind::Value)
                        .map(|a| &a.r#type)
                    {
                        inner.classes.push((v.clone(), target.clone()));
                    }
                    let body = Box::new(inner.expr(body)?);
                    if let Some(object) = object {
                        Expr::ElementsOf {
                            all: op == "forAll",
                            var: v.clone(),
                            object: Box::new(object),
                            list,
                            body,
                        }
                    } else if op == "exists" {
                        Expr::Exists {
                            var: v.clone(),
                            list,
                            body,
                        }
                    } else {
                        Expr::ForAll {
                            var: v.clone(),
                            list,
                            body,
                        }
                    }
                }
                (
                    "select" | "reject" | "collect" | "any" | "one" | "isUnique" | "sortedBy"
                    | "closure" | "iterate",
                    _,
                    _,
                ) => {
                    return self.refuse(format!(
                        "->{op} builds or searches collections: outside the conditions of qed (queries are planned, roadmap step 24)"
                    ));
                }
                _ => return self.refuse(format!("->{op} is outside qed's subset of OCL")),
            },
            X::Bin(op, a, b) => {
                if op == ">"
                    && let (X::Call(t, f, args, _), X::Int(0)) = (&**a, &**b)
                    && f == "indexOf"
                    && args.len() == 1
                {
                    return Ok(Expr::Contains {
                        text: Box::new(self.expr(t)?),
                        part: Box::new(self.expr(&args[0])?),
                    });
                }
                let o = match op.as_str() {
                    "and" => BinaryOp::And,
                    "or" => BinaryOp::Or,
                    "implies" => {
                        return Ok(Expr::Binary {
                            op: BinaryOp::Or,
                            lhs: Box::new(Expr::Unary {
                                op: UnaryOp::Not,
                                operand: Box::new(self.expr(a)?),
                            }),
                            rhs: Box::new(self.expr(b)?),
                        });
                    }
                    "xor" => return self.refuse("xor: write it with and, or and not in qed"),
                    "=" => BinaryOp::Eq,
                    "<>" => BinaryOp::Ne,
                    "<" => BinaryOp::Lt,
                    "<=" => BinaryOp::Le,
                    ">" => BinaryOp::Gt,
                    ">=" => BinaryOp::Ge,
                    "+" => BinaryOp::Add,
                    "-" => BinaryOp::Sub,
                    "*" => BinaryOp::Mul,
                    "/" | "div" | "mod" => {
                        return self.refuse(format!(
                            "{op}: qed has no division, so that every expression is total"
                        ));
                    }
                    other => return self.refuse(format!("{other} is outside qed's subset of OCL")),
                };
                Expr::Binary {
                    op: o,
                    lhs: Box::new(self.expr(a)?),
                    rhs: Box::new(self.expr(b)?),
                }
            }
            X::Not(a) => Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(self.expr(a)?),
            },
            X::Neg(a) => match &**a {
                X::Int(n) => Expr::IntLit { value: -n },
                X::Real(r) => Expr::DecimalLit {
                    value: format!("-{r}"),
                },
                other => Expr::Unary {
                    op: UnaryOp::Neg,
                    operand: Box::new(self.expr(other)?),
                },
            },
            X::If(c, a, b) => {
                let (chosen, other) = (self.expr(a)?, self.expr(b)?);
                // qed chooses between values; between conditions, `and`
                // and `or` say it.
                let condition = |e: &Expr| {
                    matches!(
                        e,
                        Expr::BoolLit { .. }
                            | Expr::Unary {
                                op: UnaryOp::Not,
                                ..
                            }
                            | Expr::Contains { .. }
                            | Expr::Exists { .. }
                            | Expr::ForAll { .. }
                    ) || matches!(e, Expr::Binary { op, .. } if !matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul))
                };
                if condition(&chosen) || condition(&other) {
                    return self.refuse(
                        "if … then … else … endif between conditions: qed chooses between values; write it with and, or",
                    );
                }
                Expr::Choice {
                    condition: Box::new(self.expr(c)?),
                    chosen: Box::new(chosen),
                    other: Box::new(other),
                }
            }
            X::Collection(k, _) => {
                return self.refuse(format!(
                    "{k}{{…}}: collection literals are outside qed's conditions"
                ));
            }
            // A library operation that never refuses is a value (step 35d).
            X::Apply(p, args)
                if p.len() == 1
                    && self
                        .model
                        .operations
                        .iter()
                        .any(|o| o.id == p[0] && !o.refuses && !o.cases.is_empty()) =>
            {
                Expr::Invoke {
                    operation: p[0].clone(),
                    args: args
                        .iter()
                        .map(|a| self.expr(a))
                        .collect::<Result<_, _>>()?,
                }
            }
            X::Apply(p, _) => {
                return self.refuse(format!(
                    "{}(…): operations are called by transitions' effects in qed, never in conditions",
                    p.join("::")
                ));
            }
        })
    }
}

/// The conjuncts on the left spine of an `and` chain, in order.
fn conjuncts(x: &X) -> Vec<&X> {
    match x {
        X::Bin(op, a, b) if op == "and" => {
            let mut v = conjuncts(a);
            v.push(b);
            v
        }
        other => vec![other],
    }
}

fn and_all(mut parts: Vec<Expr>) -> Option<Expr> {
    let first = if parts.is_empty() {
        return None;
    } else {
        parts.remove(0)
    };
    Some(parts.into_iter().fold(first, |acc, p| Expr::Binary {
        op: BinaryOp::And,
        lhs: Box::new(acc),
        rhs: Box::new(p),
    }))
}

/// `x >= a and x <= b` on `x`, as a range; `>` and `<` exclude a bound,
/// and bounds with decimals keep the most written (`x > 0 and x <= 1.5`).
fn bounds(x: &X, on: &X) -> Option<Range> {
    let number = |v: &X| match v {
        X::Int(n) => Some((*n < 0, n.unsigned_abs().to_string())),
        X::Real(s) => Some((false, s.clone())),
        X::Neg(b) => match &**b {
            X::Int(n) => Some((true, n.to_string())),
            X::Real(s) => Some((true, s.clone())),
            _ => None,
        },
        _ => None,
    };
    let X::Bin(op, a, b) = x else { return None };
    let (X::Bin(o1, l1, r1), X::Bin(o2, l2, r2)) = (&**a, &**b) else {
        return None;
    };
    let ops = matches!(o1.as_str(), ">=" | ">") && matches!(o2.as_str(), "<=" | "<");
    if op != "and" || !ops || **l1 != *on || **l2 != *on {
        return None;
    }
    let (lo, hi) = (number(r1)?, number(r2)?);
    let places = |s: &str| {
        s.split_once('.')
            .map_or(0, |(_, f)| f.trim_end_matches('0').len())
    };
    let k = places(&lo.1).max(places(&hi.1)) as u32;
    let count = |(negative, s): (bool, String)| {
        let v = qed_model::decimals::count(&s, k)?;
        Some(if negative { -v } else { v })
    };
    Some(Range {
        min: count(lo)?,
        max: count(hi)?,
        decimals: (k > 0).then_some(i64::from(k)),
        min_excluded: o1 == ">",
        max_excluded: o2 == "<",
    })
}

fn state_of(sm: &qed_model::ir::StateMachine, x: &X, pre: bool) -> Option<String> {
    match x {
        X::Call(s, op, args, p) if **s == X::SelfRef && op == "oclIsInState" && *p == pre => {
            match args.as_slice() {
                [X::Name(n)] => sm
                    .states
                    .iter()
                    .find(|st| &st.name == n)
                    .map(|st| st.id.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

fn param_type(m: &Model, ty: &str) -> Option<TypeRef> {
    Some(match ty {
        "Integer" => TypeRef::PrimTypeRef {
            prim: PrimType::Int,
        },
        "Boolean" => TypeRef::PrimTypeRef {
            prim: PrimType::Bool,
        },
        "Real" => TypeRef::PrimTypeRef {
            prim: PrimType::Decimal,
        },
        "String" => TypeRef::PrimTypeRef {
            prim: PrimType::String,
        },
        other => TypeRef::EnumTypeRef {
            target: m.enums.iter().find(|e| e.name == other)?.id.clone(),
        },
    })
}

/// Import OCL constraints into a model: the patch that makes the model say
/// what the constraints say.
pub fn import(model_text: &str, ocl: &str) -> Result<Imported, String> {
    let old = tuml::parse(model_text).map_err(|e| format!("the model: {e}"))?;
    let constraints = syntax::parse(ocl)?;
    let exported = syntax::parse(&export(&old)?)?;
    let mut m = old.clone();
    let mut notes = Vec::new();
    // Events, in order of their constraints: class, event, constraints.
    let mut events_seen: Vec<(String, String, Vec<&Constraint>)> = Vec::new();
    for c in &constraints {
        let line = c.line;
        let refuse = |what: String| Err(format!("line {line}: {what}"));
        // An operation or a query has a result; an event has none.
        let is_operation = c.context.params.is_some() && c.context.ty.is_some();
        if is_operation {
            // An operation of the model: its contract must be the model's.
            let same = exported.iter().any(|e| {
                e.context == c.context && e.kind == c.kind && e.name == c.name && e.expr == c.expr
            });
            if !same {
                return refuse(format!(
                    "the contract of {} differs from the model's; operation contracts and queries are changed in qed",
                    c.context.feature.as_deref().unwrap_or("?")
                ));
            }
            continue;
        }
        let Some(ci) = m.classes.iter().position(|k| k.name == c.context.class) else {
            return refuse(format!("the model has no class {}", c.context.class));
        };
        match (c.kind.as_str(), &c.context.feature, &c.context.params) {
            ("inv", None, None) => {
                let name = c.name.clone().ok_or_else(|| {
                    format!("line {line}: an invariant needs a name, which becomes the rule's")
                })?;
                let class = &old.classes[ci];
                if let Some(a) = name.strip_suffix("Range").and_then(|n| {
                    class
                        .attributes_named(n)
                        .and_then(|found| found.first().copied())
                }) {
                    if a.multiplicity.upper == Some(1)
                        && let Some(r) = bounds(
                            &c.expr,
                            &X::Prop(Box::new(X::SelfRef), a.name.clone(), false),
                        )
                    {
                        let ai = class
                            .attrs
                            .iter()
                            .position(|x| x.id == a.id)
                            .expect("found");
                        m.classes[ci].attrs[ai].range = Some(r);
                        continue;
                    }
                    let same = exported
                        .iter()
                        .any(|e| e.context == c.context && e.name == c.name && e.expr == c.expr);
                    if !same {
                        return refuse(format!(
                            "{name}: the bounds of the list {} differ from the model's; change them in qed",
                            words(&a.name)
                        ));
                    }
                    continue;
                }
                let rule = name.clone();
                if !words(&rule).split(' ').all(tuml::names::is_valid_word) {
                    return refuse(format!(
                        "{name}: a rule's name is lower-case words in camelCase (neverMoreThanProgrammed)"
                    ));
                }
                // A rule exported and read back unchanged keeps the model's
                // wording, which OCL cannot always say (a conversion, a
                // number with its unit: a product by a factor in OCL).
                let unchanged = exported
                    .iter()
                    .any(|e| e.context == c.context && e.name == c.name && e.expr == c.expr);
                if unchanged && class.invariants.iter().any(|i| i.name == rule) {
                    continue;
                }
                let scope = Scope {
                    model: &old,
                    class: Some(class),
                    params: Vec::new(),
                    vars: Vec::new(),
                    classes: Vec::new(),
                    when: When::Now,
                    line,
                };
                let expr = scope.expr(&c.expr)?;
                let invs = &mut m.classes[ci].invariants;
                match invs.iter_mut().find(|i| i.name == rule) {
                    Some(i) => i.expr = expr,
                    None => invs.push(Invariant {
                        id: format!("{}.{}", class.name, rule),
                        name: rule,
                        params: Vec::new(),
                        expr,
                        description: None,
                    }),
                }
            }
            ("derive", Some(name), None) => {
                let class = &old.classes[ci];
                let scope = Scope {
                    model: &old,
                    class: Some(class),
                    params: Vec::new(),
                    vars: Vec::new(),
                    classes: Vec::new(),
                    when: When::Now,
                    line,
                };
                let value = scope.expr(&c.expr)?;
                let derived = &mut m.classes[ci].derived;
                match derived.iter_mut().find(|d| &d.name == name) {
                    Some(d) => d.value = value,
                    None => derived.push(qed_model::ir::Derived {
                        id: format!("{}.{name}", class.name),
                        name: name.clone(),
                        value,
                        description: None,
                    }),
                }
            }
            ("init", Some(attr), None) => {
                let class = &old.classes[ci];
                let ai = class
                    .attrs
                    .iter()
                    .position(|a| &a.name == attr)
                    .ok_or_else(|| {
                        format!("line {line}: {} has no attribute {attr}", class.name)
                    })?;
                let scope = Scope {
                    model: &old,
                    class: None,
                    params: Vec::new(),
                    vars: Vec::new(),
                    classes: Vec::new(),
                    when: When::Now,
                    line,
                };
                m.classes[ci].attrs[ai].initial = Some(scope.expr(&c.expr)?);
            }
            ("pre" | "post", Some(event), Some(_)) => {
                match events_seen
                    .iter_mut()
                    .find(|(k, e, _)| *k == c.context.class && e == event)
                {
                    Some((_, _, cs)) => cs.push(c),
                    None => events_seen.push((c.context.class.clone(), event.clone(), vec![c])),
                }
            }
            (kind, _, _) => {
                return refuse(format!(
                    "\"{kind}\" in this context is outside what qed imports: invariants, initial values, and the preconditions and postcondition of an event"
                ));
            }
        }
    }
    for (class_name, event, cs) in &events_seen {
        import_event(&old, &mut m, class_name, event, cs)?;
    }
    for c in &old.classes {
        for i in &c.invariants {
            let name = rule_name(&i.name);
            if !constraints
                .iter()
                .any(|k| k.context.class == c.name && k.name.as_deref() == Some(&name))
            {
                notes.push(format!(
                    "the rule \"{}\" of {} is not in the OCL: kept",
                    i.name, c.name
                ));
            }
        }
    }
    let old_text = tuml::print(&old).map_err(|e| e.to_string())?;
    let new_text = tuml::print(&m).map_err(|e| e.to_string())?;
    // The new model must read back as written.
    let reread =
        tuml::parse(&new_text).map_err(|e| format!("the imported model does not read: {e}"))?;
    let new_text = tuml::print(&reread).map_err(|e| e.to_string())?;
    if new_text == old_text {
        return Ok(Imported { patch: None, notes });
    }
    let patch = patch(&old, &old_text, &new_text)?;
    Ok(Imported {
        patch: Some(patch),
        notes,
    })
}

/// The top-level blocks of a canonical model text.
fn blocks(text: &str) -> Vec<String> {
    text.split("\n\n")
        .map(|b| b.trim_matches('\n').to_string())
        .filter(|b| !b.is_empty())
        .collect()
}

/// The key of a declaration block: its first line, up to the colon.
fn key(block: &str) -> String {
    let first = block.lines().next().unwrap_or_default();
    first.split(':').next().unwrap_or(first).to_string()
}

/// A patch from one canonical model text to another: changed declarations
/// replaced, new ones added. Checked: applying it gives the new text.
fn patch(old: &Model, old_text: &str, new_text: &str) -> Result<String, String> {
    let (a, b) = (blocks(old_text), blocks(new_text));
    let mut replace = Vec::new();
    let mut add = Vec::new();
    for block in b.iter().skip(1) {
        match a.iter().skip(1).find(|x| key(x) == key(block)) {
            Some(x) if x == block => {}
            Some(_) => replace.push(block),
            None => add.push(block),
        }
    }
    // Written by the printing grammar of patches (step 56a).
    let mut operations = Vec::new();
    if !replace.is_empty() {
        operations.push(Operation::Replacement {
            declarations: replace.into_iter().cloned().collect(),
        });
    }
    if !add.is_empty() {
        operations.push(Operation::Addition {
            declarations: add.into_iter().cloned().collect(),
        });
    }
    let p = qed_model::patch_printer::print(&Patch {
        model: old.name.clone(),
        version: old.version,
        description: None,
        operations,
    })
    .ok_or("the patch cannot be printed")?;
    let applied = tuml::apply(old_text, &p)
        .map_err(|e| format!("the imported patch does not apply: {e}\n{p}"))?;
    let applied = tuml::print(&applied).map_err(|e| e.to_string())?;
    if applied != new_text {
        return Err(format!(
            "the imported patch does not give the imported model:\n{p}"
        ));
    }
    Ok(p)
}
