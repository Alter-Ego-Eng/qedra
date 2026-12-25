//! The operations of a metamodel as Rust and Lean functions (step 35e): an
//! operation that walks the IR (`Operation uses with e (Expr) …, decreasing
//! the e`) is written once in the model, then generated for qed's Rust code
//! and for its Lean gate. A case that tests the kind of the decreasing
//! object (`if the e is a Binary`) reads that kind's fields; `the parts of
//! the e` are the objects of its class it directly holds. In Lean the
//! function recurses on its object structurally (`termination_by
//! structural`), so Lean's kernel checks that it ends; in Rust it is a plain
//! function, tested back to back with the hand-written walk it replaces
//! (`crates/model/tests/self_rules.rs`).

use super::*;
use crate::rust_rules::bare;
use qed_model::ir::{Case, Operation};
use std::cell::RefCell;

/// What a Lean operation's body needs while it is generated: its name and
/// parameters, and the helpers over lists of parts it calls.
pub(super) struct LeanOp {
    id: String,
    name: String,
    /// Each parameter's Lean name, in order.
    params: Vec<String>,
    /// Helper definitions, generated in the same `mutual` block.
    helpers: Vec<String>,
}

pub(super) type LeanOpCell = RefCell<Option<LeanOp>>;

impl<'m> Meta<'m> {
    /// The operations with a body.
    fn body_ops(&self) -> impl Iterator<Item = &'m Operation> {
        self.model.operations.iter().filter(|o| !o.cases.is_empty())
    }

    /// The class of an operation's decreasing object, if it has one.
    fn measure_class(&self, o: &Operation) -> Option<(&'m str, &'m Class)> {
        let n = o.measure.as_deref()?;
        let p = o.params.iter().find(|p| p.name == n)?;
        let TypeRef::ClassTypeRef { target } = &p.r#type else {
            return None;
        };
        let c = self.any_class(target)?;
        Some((self.leak(n), c))
    }

    /// A class by id, of the metamodel or of a model it uses (`TypeRef` of
    /// `types.tuml`, read by an operation of `qed.tuml`).
    pub(super) fn any_class(&self, id: &str) -> Option<&'m Class> {
        let model: &'m Model = self.model;
        std::iter::once(model)
            .chain(self.used.iter())
            .flat_map(|m| &m.classes)
            .find(|c| c.id == id)
    }

    fn leak(&self, n: &str) -> &'m str {
        // The measure is a parameter of an operation of the model.
        self.model
            .operations
            .iter()
            .flat_map(|o| &o.params)
            .map(|p| p.name.as_str())
            .find(|p| *p == n)
            .expect("a parameter of the model")
    }

    /// A class that terms are read against: an operation's terms read no
    /// attributes of an object of their own.
    fn term_class(&self, o: &Operation) -> Result<&'m Class, CartridgeError> {
        match self.measure_class(o) {
            Some((_, c)) => Ok(c),
            // Operations of a model without classes (the naming
            // conventions) read only their parameters.
            None => Ok(self.model.classes.first().unwrap_or_else(|| {
                static NONE: std::sync::OnceLock<Class> = std::sync::OnceLock::new();
                NONE.get_or_init(|| Class {
                    synonyms: Vec::new(),
                    id: String::new(),
                    name: String::new(),
                    r#abstract: false,
                    superclass: None,
                    attrs: Vec::new(),
                    invariants: Vec::new(),
                    statemachine: None,
                    description: None,
                    derived: Vec::new(),
                    owners: Vec::new(),
                })
            })),
        }
    }

    /// The case's kind as a variant of the decreasing object's class, and
    /// the condition and result with the fields of that kind read as
    /// parameters (`the lhs of the e` → `e_lhs`), with those fields.
    #[allow(clippy::type_complexity)]
    fn narrowed(
        &self,
        o: &Operation,
        case: &Case,
    ) -> Result<
        (
            Option<&'m Class>,
            Option<Expr>,
            Option<Expr>,
            Vec<&'m Attribute>,
        ),
        CartridgeError,
    > {
        let mut condition = case.condition.clone();
        let mut result = case.result.clone();
        let Some(kind) = &case.kind else {
            return Ok((None, condition, result, Vec::new()));
        };
        let (m, _) = self
            .measure_class(o)
            .ok_or_else(|| unsupported(&o.id, "a kind test without a decreasing object"))?;
        let v = self
            .any_class(kind)
            .ok_or_else(|| unsupported(&o.id, "a kind that is not in the metamodel"))?;
        let fields = self.fields(v);
        let mut used: Vec<&'m Attribute> = Vec::new();
        for e in condition.iter_mut().chain(result.iter_mut()) {
            narrow(e, m, &fields, &mut used);
        }
        Ok((Some(v), condition, result, used))
    }

    /// Each operation with a body as a Rust function.
    pub(super) fn rust_ops(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        for o in self.body_ops() {
            let c = self.term_class(o)?;
            let mut params = Vec::new();
            let mut lets = String::new();
            for p in &o.params {
                let n = rust_ident(&snake(&p.name));
                let t = match &p.r#type {
                    TypeRef::ClassTypeRef { target } => format!("&{}", last(target)),
                    TypeRef::PrimTypeRef {
                        prim: PrimType::String | PrimType::Id,
                    } => "&str".into(),
                    TypeRef::PrimTypeRef {
                        prim: prim @ (PrimType::Int | PrimType::Bool),
                    } => prim_type(prim, true),
                    _ => {
                        return Err(unsupported(
                            &o.id,
                            "a parameter that is not an object, a text, an integer or a boolean",
                        ));
                    }
                };
                if !t.starts_with('&') {
                    // Terms read parameters through references, as elements.
                    lets.push_str(&format!("    let {n} = &{n};\n"));
                }
                params.push(format!("{n}: {t}"));
            }
            let result = match &o.result.r#type {
                TypeRef::PrimTypeRef {
                    prim: prim @ (PrimType::Bool | PrimType::Int | PrimType::String),
                } => prim_type(prim, true),
                _ => {
                    return Err(unsupported(
                        &o.id,
                        "a result that is not a boolean, an integer or a text",
                    ));
                }
            };
            if o.refuses {
                return Err(unsupported(&o.id, "an operation that may refuse"));
            }
            // Each case: its test as a condition (`if let …` when it tests a
            // kind), the same test as a value (`matches!`), and its value.
            let mut cases = Vec::new();
            for case in &o.cases {
                let (kind, condition, value, fields) = self.narrowed(o, case)?;
                let value = value
                    .as_ref()
                    .ok_or_else(|| unsupported(&o.id, "a case that refuses"))?;
                let literal = match value {
                    Expr::BoolLit { value } => Some(*value),
                    _ => None,
                };
                let value_expr = value;
                let value = self.rust_term(c, value_expr, &o.id)?;
                // A text given is owned (`String`), whatever its term is.
                let value = if result == "String" {
                    super::rust_rules::owned_text(value_expr, value)
                } else {
                    bare(value)
                };
                let condition = condition
                    .as_ref()
                    .map(|g| self.rust_term(c, g, &o.id).map(bare))
                    .transpose()?;
                let tests = match kind {
                    Some(v) => {
                        let (m, root) = self.measure_class(o).expect("narrowed");
                        let binds: Vec<String> = fields
                            .iter()
                            .map(|a| {
                                format!(
                                    "{}: {}",
                                    rust_ident(&snake(&a.name)),
                                    rust_ident(&snake(&format!("{m}_{}", a.name)))
                                )
                            })
                            .collect();
                        let binds = if binds.is_empty() {
                            "..".to_string()
                        } else {
                            format!("{}, ..", binds.join(", "))
                        };
                        let pattern = format!("{}::{} {{ {binds} }}", root.name, v.name);
                        let m = rust_ident(&snake(m));
                        Some(match &condition {
                            Some(g) => (
                                format!("let {pattern} = {m} && {g}"),
                                format!("matches!({m}, {pattern} if {g})"),
                            ),
                            None => (
                                format!("let {pattern} = {m}"),
                                format!("matches!({m}, {pattern})"),
                            ),
                        })
                    }
                    None => condition.map(|g| (g.clone(), g)),
                };
                cases.push((tests, value, literal));
            }
            if cases[..cases.len() - 1].iter().any(|(t, _, _)| t.is_none())
                || cases.last().is_some_and(|(t, _, _)| t.is_some())
            {
                return Err(unsupported(
                    &o.id,
                    "\"otherwise\" not last, or a last case with a condition",
                ));
            }
            // A boolean operation whose cases give true or false is one
            // condition: `A || (!B && C)`, as clippy asks.
            let body = if cases[..cases.len() - 1].iter().all(|(_, _, l)| l.is_some())
                && result == "bool"
            {
                let (_, last_value, _) = cases.last().expect("a body has cases");
                let mut e = last_value.clone();
                for (tests, _, literal) in cases[..cases.len() - 1].iter().rev() {
                    let (_, t) = tests.as_ref().expect("checked above");
                    e = match (literal, e.as_str()) {
                        (Some(true), "false") => t.clone(),
                        (Some(true), _) => format!("{t} || {e}"),
                        (_, "true") => format!("!({t})"),
                        _ => format!("!({t}) && {e}"),
                    };
                }
                format!("    {e}\n")
            } else {
                let mut body = String::new();
                for (tests, value, _) in &cases {
                    match tests {
                        Some((t, _)) => body
                            .push_str(&format!("    if {t} {{\n        return {value};\n    }}\n")),
                        None => body.push_str(&format!("    {value}\n")),
                    }
                }
                body
            };
            let sentence = format!("Operation \"{}\".", qed_model::tuml::names::words(&o.name));
            let doc = match &o.description {
                Some(d) => format!("{sentence}\n\n{d}"),
                None => sentence,
            };
            s.push_str(&format!(
                "\n{}#[rustfmt::skip]\npub fn {}({}) -> {result} {{\n{lets}{body}}}\n",
                rust_doc(&Some(doc), ""),
                rust_ident(&snake(&o.name)),
                params.join(", ")
            ));
        }
        Ok(s)
    }

    /// The call of an operation of the metamodel, in Rust: objects and
    /// texts are passed by reference.
    pub(super) fn rust_call(
        &self,
        c: &'m Class,
        operation: &str,
        args: &[Expr],
        rule: &str,
    ) -> Result<String, CartridgeError> {
        let o = self
            .model
            .operations
            .iter()
            .find(|o| o.id == operation)
            .ok_or_else(|| unsupported(rule, "a call of an operation of another model"))?;
        let mut out = Vec::new();
        for (p, a) in o.params.iter().zip(args) {
            let t = bare(self.rust_term(c, a, rule)?);
            // `*part`: a reference already, passed as it is.
            let reference = t
                .strip_prefix('*')
                .filter(|r| r.chars().all(|ch| ch.is_alphanumeric() || ch == '_'));
            out.push(match (&p.r#type, reference) {
                (
                    TypeRef::ClassTypeRef { .. }
                    | TypeRef::PrimTypeRef {
                        prim: PrimType::String | PrimType::Id,
                    },
                    Some(r),
                ) => r.to_string(),
                (
                    TypeRef::ClassTypeRef { .. }
                    | TypeRef::PrimTypeRef {
                        prim: PrimType::String | PrimType::Id,
                    },
                    None,
                ) => format!("&{t}"),
                _ => t,
            });
        }
        Ok(format!(
            "{}({})",
            rust_ident(&snake(&o.name)),
            out.join(", ")
        ))
    }

    /// Each operation with a body as a Lean function, with the helpers over
    /// lists of parts it needs in one `mutual` block, recursing structurally.
    pub(super) fn lean_ops(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        for o in self.body_ops() {
            if s.is_empty() {
                s.push_str("\n/-! ## Operations -/\n");
            }
            let c = self.term_class(o)?;
            let name = lean_ident(&o.name);
            let params: Vec<String> = o.params.iter().map(|p| lean_ident(&p.name)).collect();
            *self.lean_op.borrow_mut() = Some(LeanOp {
                id: o.id.clone(),
                name: name.clone(),
                params: params.clone(),
                helpers: Vec::new(),
            });
            let mut sig = Vec::new();
            for p in &o.params {
                let t = match &p.r#type {
                    TypeRef::ClassTypeRef { target } => last(target).to_string(),
                    TypeRef::PrimTypeRef {
                        prim: PrimType::String | PrimType::Id,
                    } => prim_type(&PrimType::String, false),
                    TypeRef::PrimTypeRef {
                        prim: prim @ (PrimType::Int | PrimType::Bool),
                    } => prim_type(prim, false),
                    _ => {
                        return Err(unsupported(
                            &o.id,
                            "a parameter that is not an object, a text, an integer or a boolean",
                        ));
                    }
                };
                sig.push(format!("({} : {t})", lean_ident(&p.name)));
            }
            let (result, boolean) = match &o.result.r#type {
                TypeRef::PrimTypeRef {
                    prim: prim @ (PrimType::Bool | PrimType::Int | PrimType::String),
                } => (prim_type(prim, false), *prim == PrimType::Bool),
                _ => {
                    return Err(unsupported(
                        &o.id,
                        "a result that is not a boolean, an integer or a text",
                    ));
                }
            };
            // From the last case to the first: each case falls through to
            // the ones after it (`rest` in a case that tests a kind).
            let mut body = String::new();
            for case in o.cases.iter().rev() {
                let (kind, condition, value, fields) = self.narrowed(o, case)?;
                let value = value
                    .as_ref()
                    .ok_or_else(|| unsupported(&o.id, "a case that refuses"))?;
                let value = match value {
                    Expr::BoolLit { value } => value.to_string(),
                    v if boolean => format!("decide {}", self.lean_expr(c, v, &o.id)?),
                    v => self.lean_expr(c, v, &o.id)?,
                };
                let condition = condition
                    .as_ref()
                    .map(|g| self.lean_expr(c, g, &o.id))
                    .transpose()?;
                body = match kind {
                    Some(v) => {
                        if body.is_empty() {
                            return Err(unsupported(&o.id, "a last case that tests a kind"));
                        }
                        let (m, _) = self.measure_class(o).expect("narrowed");
                        let args: String = self
                            .fields(v)
                            .iter()
                            .map(|a| {
                                if fields.iter().any(|f| f.id == a.id) {
                                    format!(" {}", lean_ident(&format!("{m}_{}", a.name)))
                                } else {
                                    " _".into()
                                }
                            })
                            .collect();
                        let chosen = match &condition {
                            Some(g) => format!("if {g} then {value} else rest"),
                            None => value,
                        };
                        format!(
                            "(let rest := {body}\n  match {} with\n  | .{}{args} => {chosen}\n  | _ => rest)",
                            lean_ident(m),
                            v.name
                        )
                    }
                    None => match &condition {
                        Some(g) if !body.is_empty() => {
                            format!("(if {g} then {value} else\n  {body})")
                        }
                        Some(_) => return Err(unsupported(&o.id, "a last case with a condition")),
                        None => value,
                    },
                };
            }
            let op = self.lean_op.borrow_mut().take().expect("set above");
            // Lean refuses a measure on a function that does not call
            // itself (the walk `calls` of the metamodel says whether it does).
            let recursive = o.cases.iter().any(|c| {
                c.condition
                    .iter()
                    .chain(&c.result)
                    .any(|e| qed_model::expr::calls(e, &o.id))
            });
            let structural = match self.measure_class(o) {
                Some((m, _)) if recursive || !op.helpers.is_empty() => {
                    format!("\ntermination_by structural {}", lean_ident(m))
                }
                _ => String::new(),
            };
            let sentence = format!("Operation \"{}\".", qed_model::tuml::names::words(&o.name));
            let doc = match &o.description {
                Some(d) => format!("{sentence}\n\n{d}"),
                None => sentence,
            };
            let def = format!(
                "{}def {name} {} : {result} :=\n  {body}{structural}\n",
                lean_doc(&Some(doc), ""),
                sig.join(" ")
            );
            if op.helpers.is_empty() {
                s.push('\n');
                s.push_str(&def);
            } else {
                s.push_str("\nmutual\n");
                s.push_str(&def);
                for h in &op.helpers {
                    s.push_str(h);
                }
                s.push_str("end\n");
            }
        }
        Ok(s)
    }

    /// The call of an operation of the metamodel, in Lean.
    pub(super) fn lean_call(
        &self,
        c: &'m Class,
        operation: &str,
        args: &[Expr],
        rule: &str,
    ) -> Result<String, CartridgeError> {
        let o = self
            .model
            .operations
            .iter()
            .find(|o| o.id == operation)
            .ok_or_else(|| unsupported(rule, "a call of an operation of another model"))?;
        let mut out = vec![lean_ident(&o.name)];
        for a in args {
            out.push(self.lean_expr(c, a, rule)?);
        }
        Ok(format!("({})", out.join(" ")))
    }

    /// `there is a part of the parts of the e such that …` in Lean: a match
    /// on the object's kind, each part read in place, and a helper for each
    /// list of parts, so that every call is on a part (structural).
    pub(super) fn lean_parts(
        &self,
        c: &'m Class,
        all: bool,
        var: &str,
        object: &Expr,
        body: &Expr,
        rule: &str,
    ) -> Result<String, CartridgeError> {
        let root = self.parts_root(rule)?;
        let (join, empty) = if all { ("&&", "true") } else { ("||", "false") };
        let at = |part: &str| -> Result<String, CartridgeError> {
            let b = qed_model::expr::rename_param(body, var, part);
            Ok(format!("decide {}", self.lean_expr(c, &b, rule)?))
        };
        let mut arms = String::new();
        // The fields of each kind that hold the union itself, as the
        // structure transformation makes them (references hold ids).
        for (variant, _, fields) in self.members(root) {
            let mut args = Vec::new();
            let mut terms = Vec::new();
            for (i, f) in fields.iter().enumerate() {
                if !holds_named(f, &root.name) {
                    args.push("_".to_string());
                    continue;
                }
                let n = format!("part{}", i + 1);
                match f.shape {
                    Shape::Many => terms.push(self.lean_parts_list(all, var, body, &n, rule, c)?),
                    Shape::Optional => {
                        return Err(unsupported(
                            rule,
                            "an optional part (only single parts and lists)",
                        ));
                    }
                    Shape::Single => terms.push(at(&n)?),
                }
                args.push(n);
            }
            if terms.is_empty() {
                continue;
            }
            arms.push_str(&format!(
                "\n      | .{}{} => {}",
                variant,
                args.iter().map(|a| format!(" {a}")).collect::<String>(),
                terms.join(&format!(" {join} "))
            ));
        }
        Ok(format!(
            "((match {} with{arms}\n      | _ => {empty}) = true)",
            self.lean_expr(c, object, rule)?
        ))
    }

    /// The class whose kinds hold one another, that the parts of the
    /// operation's decreasing object are of.
    fn parts_root(&self, rule: &str) -> Result<&'m Class, CartridgeError> {
        let id = self
            .lean_op
            .borrow()
            .as_ref()
            .map(|op| op.id.clone())
            .ok_or_else(|| unsupported(rule, "the parts of an object outside an operation"))?;
        let o = self
            .model
            .operations
            .iter()
            .find(|o| o.id == id)
            .expect("the operation being generated");
        let (_, c) = self.measure_class(o).ok_or_else(|| {
            unsupported(
                rule,
                "the parts of an object the operation does not decrease",
            )
        })?;
        Ok(match &c.superclass {
            Some(s) => self
                .model
                .classes
                .iter()
                .find(|k| &k.name == s)
                .unwrap_or(c),
            None => c,
        })
    }

    /// A helper over a list of parts: the condition on each, joined.
    fn lean_parts_list(
        &self,
        all: bool,
        var: &str,
        body: &Expr,
        list: &str,
        rule: &str,
        c: &'m Class,
    ) -> Result<String, CartridgeError> {
        let (name, params, k) = {
            let cell = self.lean_op.borrow();
            let op = cell
                .as_ref()
                .ok_or_else(|| unsupported(rule, "the parts of an object outside an operation"))?;
            (op.name.clone(), op.params.clone(), op.helpers.len() + 1)
        };
        let helper = format!("{name}.parts{k}");
        let list_type = format!("{}List", self.parts_root(rule)?.name);
        let (join, empty) = if all { ("&&", "true") } else { ("||", "false") };
        let b = qed_model::expr::rename_param(body, var, "part");
        let term = self.lean_expr(c, &b, rule)?;
        let args = params.join(" ");
        let def = format!(
            "def {helper} (parts : {list_type}){} : Bool :=\n  match parts with\n  | .nil => {empty}\n  | .cons part rest => decide {term} {join} {helper} rest {args}\ntermination_by structural parts\n",
            self.lean_op_sig()
        );
        self.lean_op
            .borrow_mut()
            .as_mut()
            .expect("checked above")
            .helpers
            .push(def);
        Ok(format!("{helper} {list} {args}"))
    }

    /// The parameters of the operation being generated, typed, for its helpers.
    fn lean_op_sig(&self) -> String {
        let cell = self.lean_op.borrow();
        let Some(op) = cell.as_ref() else {
            return String::new();
        };
        let o = self
            .model
            .operations
            .iter()
            .find(|o| o.id == op.id)
            .expect("the operation being generated");
        o.params
            .iter()
            .map(|p| {
                let t = match &p.r#type {
                    TypeRef::ClassTypeRef { target } => last(target).to_string(),
                    TypeRef::PrimTypeRef {
                        prim: PrimType::String | PrimType::Id,
                    } => prim_type(&PrimType::String, false),
                    TypeRef::PrimTypeRef {
                        prim: PrimType::Int,
                    } => prim_type(&PrimType::Int, false),
                    _ => prim_type(&PrimType::Bool, false),
                };
                format!(" ({} : {t})", lean_ident(&p.name))
            })
            .collect()
    }
}

/// `the lhs of the e`, where the case tests the kind of `e`, read as the
/// parameter `e_lhs` that the case binds.
fn narrow<'m>(e: &mut Expr, m: &str, fields: &[&'m Attribute], used: &mut Vec<&'m Attribute>) {
    if let Expr::Member { object, attr } = e
        && matches!(&**object, Expr::ParamRef { name } if name == m)
        && let Some(a) = fields.iter().find(|a| &a.id == attr)
    {
        if !used.iter().any(|u| u.id == a.id) {
            used.push(a);
        }
        *e = Expr::ParamRef {
            name: format!("{m}_{}", a.name),
        };
        return;
    }
    for c in e.children_mut() {
        narrow(c, m, fields, used);
    }
}
