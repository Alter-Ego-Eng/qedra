//! The queries of a metamodel (step 27): each a method of its class in Rust
//! and a function in Lean, from the same condition, with Lean theorems that
//! say which elements it gives and, when it is ordered by an integer, that
//! they are in order. qed's own code asks the model's questions through them
//! instead of writing the same filter by hand.
//!
//! Parameters are arguments; a value outside a parameter's range or length
//! gives no answer (`None`), as a service refuses it. An ordering is a
//! stable sort on both sides, so equal keys keep the order of the list.

use super::*;
use crate::rust_rules::bare;
use qed_cartridge_api::targets::{self, ValueKind};
use qed_model::ir::{Ordering, Parameter, PrimType, Query};

/// Lean binders (name, type) and the condition their values must meet.
type LeanParams = (Vec<(String, String)>, Option<String>);

/// The parts of a query the self cartridge generates.
struct Shape<'m> {
    class: &'m Class,
    list: &'m Attribute,
    element: &'m str,
    condition: Option<&'m Expr>,
    ordering: Option<(&'m Ordering, Option<&'m Attribute>)>,
}

/// Whether a name is read in a generated body, as a whole word.
pub(super) fn reads(body: &str, v: &str) -> bool {
    body.match_indices(v).any(|(i, _)| {
        let before = body[..i].chars().next_back();
        let after = body[i + v.len()..].chars().next();
        !before.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
            && !after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
    })
}

impl<'m> Meta<'m> {
    /// A parameter's type in Rust and in Lean, and whether the Rust
    /// argument is a value that the body reads through a reference, as the
    /// terms read elements (`(*n)`): numbers, booleans and enumerations are
    /// passed by value and rebound; texts are `&str`.
    pub(super) fn param_types(
        &self,
        p: &Parameter,
        owner: &str,
    ) -> Result<(String, String, bool), CartridgeError> {
        Ok(match &p.r#type {
            TypeRef::PrimTypeRef { prim } => match prim {
                PrimType::Int | PrimType::Bool => {
                    (prim_type(prim, true), prim_type(prim, false), true)
                }
                PrimType::String | PrimType::Id | PrimType::Decimal => {
                    ("&str".into(), prim_type(&PrimType::String, false), false)
                }
                PrimType::Moment | PrimType::Date => {
                    return Err(unsupported(
                        owner,
                        &format!(
                            "the parameter `{}`: a moment or a date in a metamodel (not generated yet)",
                            p.name
                        ),
                    ));
                }
            },
            TypeRef::EnumTypeRef { target } => (last(target), last(target), true),
            TypeRef::ClassTypeRef { .. } => {
                return Err(unsupported(
                    owner,
                    "a parameter that is an object (not generated yet)",
                ));
            }
        })
    }

    /// The Rust arguments of parameters, the lines that rebind those read
    /// through a reference, and the condition that refuses a value outside
    /// a range or length (none when no parameter has one). `body` is the
    /// generated code that reads them.
    pub(super) fn rust_params(
        &self,
        params: &[Parameter],
        body: &str,
        owner: &str,
    ) -> Result<(Vec<String>, String, Option<String>), CartridgeError> {
        let (mut args, mut prologue, mut outside) = (Vec::new(), String::new(), Vec::new());
        for p in params {
            let v = rust_ident(&snake(&p.name));
            let (ty, _, by_value) = self.param_types(p, owner)?;
            let checked = p.range.is_some() || p.length.is_some();
            if !reads(body, &v) && !checked {
                args.push(format!("_{v}: {ty}"));
                continue;
            }
            args.push(format!("{v}: {ty}"));
            if by_value {
                prologue.push_str(&format!("        let {v} = &{v};\n"));
            }
            if let Some(r) = &p.range {
                outside.push(format!("!({}..={}).contains({v})", r.min, r.max));
            }
            if let Some(n) = p.length {
                outside.push(format!("{v}.chars().count() > {n}"));
            }
        }
        let outside = (!outside.is_empty()).then(|| outside.join(" || "));
        Ok((args, prologue, outside))
    }

    /// The Lean binders of parameters, and the condition a value must meet
    /// (its range and length; none when no parameter has one).
    pub(super) fn lean_params(
        &self,
        params: &[Parameter],
        owner: &str,
    ) -> Result<LeanParams, CartridgeError> {
        let (mut binders, mut inside) = (Vec::new(), Vec::new());
        for p in params {
            let v = lean_ident(&p.name);
            let (_, ty, _) = self.param_types(p, owner)?;
            if let Some(r) = &p.range {
                inside.push(format!("({} : Int) ≤ {v} ∧ {v} ≤ ({} : Int)", r.min, r.max));
            }
            if let Some(n) = p.length {
                inside.push(format!("{v}.length ≤ {n}"));
            }
            binders.push((v, ty));
        }
        let inside = (!inside.is_empty()).then(|| inside.join(" ∧ "));
        Ok((binders, inside))
    }

    /// A query of a list of a class, without projection: what the self
    /// cartridge generates.
    fn shape(&self, q: &'m Query) -> Result<Shape<'m>, CartridgeError> {
        let refuse = |why: &str| Err(unsupported(&q.id, why));
        let (Some(ctx), Some(list), Some(element)) = (&q.context, &q.list, &q.element) else {
            return refuse("a metamodel has no stored objects: query a list of a class");
        };
        let class = self
            .model
            .classes
            .iter()
            .find(|c| &c.name == ctx)
            .ok_or_else(|| unsupported(&q.id, "a class that is not in the metamodel"))?;
        let ordering = match &q.ordering {
            None => None,
            Some(o) => {
                let key = match &o.key {
                    None => None,
                    Some(k) => Some(self.any_attr(k).ok_or_else(|| {
                        unsupported(
                            &q.id,
                            "an ordering by an attribute that is not in the metamodel",
                        )
                    })?),
                };
                // `model/transformations/self.tuml` refuses orderings by an
                // optional attribute or a decimal (the IR keeps decimals as
                // texts); a key of another package, which it does not read,
                // is checked here.
                let compared = key.map_or_else(
                    || self.list_attr(class, list, &q.id).map(|l| l.r#type.clone()),
                    |a| Ok(a.r#type.clone()),
                )?;
                let elsewhere = |a: &Attribute| {
                    !self
                        .model
                        .classes
                        .iter()
                        .any(|c| c.attrs.iter().any(|b| b.id == a.id))
                };
                if key.is_some_and(|a| elsewhere(a) && a.multiplicity.lower == 0) {
                    return refuse(
                        "an ordering by an optional attribute (absent values have no place yet)",
                    );
                }
                if key.is_some_and(elsewhere)
                    && compared
                        == (TypeRef::PrimTypeRef {
                            prim: PrimType::Decimal,
                        })
                {
                    return refuse("an ordering by a decimal, which a metamodel keeps as a text");
                }
                Some((o, key))
            }
        };
        Ok(Shape {
            class,
            list: self.list_attr(class, list, &q.id)?,
            element,
            condition: q.condition.as_ref(),
            ordering,
        })
    }

    /// A sentence for the documentation: the query as written.
    fn sentence(q: &Query) -> Result<String, CartridgeError> {
        let text =
            qed_model::tuml::query_text(q).map_err(|e| unsupported(&q.id, &e.to_string()))?;
        let body = text.split_once(":\n  ").map_or(text.as_str(), |(_, b)| b);
        Ok(body.trim_end_matches('.').to_string())
    }

    /// Each query as a method of its class giving references to the
    /// elements of its list that meet its condition, in their order or the
    /// query's; `None` for a parameter outside its range.
    pub(super) fn rust_queries(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        for q in &self.model.queries {
            let shape = self.shape(q)?;
            let v = rust_ident(&snake(shape.element));
            let field = rust_ident(&snake(&shape.list.name));
            let ty = base_type(shape.list, true);
            let mut body = match shape.condition {
                Some(cond) => {
                    let cond = bare(self.rust_term(shape.class, cond, &q.id)?);
                    format!("self.{field}.iter().filter(|&{v}| {cond}).collect()")
                }
                None => format!("self.{field}.iter().collect()"),
            };
            if let Some((o, key)) = shape.ordering {
                // The sort clippy asks for: by key for integers, by
                // comparison for texts; both stable.
                let int = key.map_or(&shape.list.r#type, |a| &a.r#type)
                    == &TypeRef::PrimTypeRef {
                        prim: PrimType::Int,
                    };
                let sort = match (key, int, o.descending) {
                    (None, _, false) => "answers.sort();".to_string(),
                    (None, _, true) => {
                        "answers.sort_by_key(|&a| std::cmp::Reverse(a));".to_string()
                    }
                    (Some(a), true, desc) => {
                        let k = format!("a.{}", rust_ident(&snake(&a.name)));
                        match desc {
                            false => format!("answers.sort_by_key(|a| {k});"),
                            true => format!("answers.sort_by_key(|a| std::cmp::Reverse({k}));"),
                        }
                    }
                    (Some(a), false, desc) => {
                        let f = rust_ident(&snake(&a.name));
                        let (x, y) = if desc { ("b", "a") } else { ("a", "b") };
                        format!("answers.sort_by(|a, b| {x}.{f}.cmp(&{y}.{f}));")
                    }
                };
                let list = list_of(&format!("&{ty}"), true);
                body =
                    format!("let mut answers: {list} = {body};\n        {sort}\n        answers");
            }
            let (args, prologue, outside) = self.rust_params(&q.params, &body, &q.id)?;
            let mut params = vec!["&self".to_string()];
            params.extend(args);
            let (ret, body) = match outside {
                Some(c) => (
                    targets::spell(
                        targets::rust(),
                        ValueKind::OptionalValues,
                        &list_of(&format!("&{ty}"), true),
                    ),
                    format!(
                        "{prologue}        if {c} {{\n            return None;\n        }}\n        Some({{\n        {body}\n        }})"
                    ),
                ),
                None => (
                    list_of(&format!("&{ty}"), true),
                    format!("{prologue}        {body}"),
                ),
            };
            s.push_str(&format!(
                "\n#[rustfmt::skip]\nimpl {} {{\n    /// Query \"{}\": {}.\n    pub fn {}({}) -> {ret} {{\n{body}\n    }}\n}}\n",
                shape.class.name,
                qed_model::tuml::names::words(&q.name),
                Self::sentence(q)?,
                rust_ident(&snake(&q.name)),
                params.join(", ")
            ));
        }
        Ok(s)
    }

    /// Each query as a function of its class, with theorems saying which
    /// elements it gives (those of the list that meet the condition) and,
    /// for an integer key, that they are in order.
    pub(super) fn lean_queries(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        for q in &self.model.queries {
            if s.is_empty() {
                s.push_str("\n/-! ## Queries -/\n");
            }
            let shape = self.shape(q)?;
            let v = lean_ident(shape.element);
            let field = lean_ident(&shape.list.name);
            let name = format!("{}.{}", shape.class.name, lean_ident(&q.name));
            let ty = base_type(shape.list, false);
            let class = &shape.class.name;
            let mut doc = format!(
                "Query \"{}\": {}.",
                qed_model::tuml::names::words(&q.name),
                Self::sentence(q)?
            );
            if let Some(d) = &q.description {
                doc.push_str("\n\n");
                doc.push_str(d);
            }
            s.push('\n');
            s.push_str(&lean_doc(&Some(doc), ""));
            let (binders, inside) = self.lean_params(&q.params, &q.id)?;
            let decl: String = binders
                .iter()
                .map(|(b, t)| format!(" ({b} : {t})"))
                .collect();
            let implicit: String = binders
                .iter()
                .map(|(b, t)| format!(" {{{b} : {t}}}"))
                .collect();
            let args: String = binders.iter().map(|(b, _)| format!(" {b}")).collect();
            let cond = shape
                .condition
                .map(|c| self.lean_expr(shape.class, c, &q.id))
                .transpose()?;
            let filtered = match &cond {
                Some(c) => format!("x.{field}.filter fun {v} => decide {c}"),
                None => format!("x.{field}"),
            };
            // The order: `le a b` when a may come before b.
            let le = shape.ordering.map(|(o, key)| {
                let read = |side: &str| match key {
                    Some(a) => format!("{side}.{}", lean_ident(&a.name)),
                    None => side.to_string(),
                };
                let (a, b) = if o.descending { ("a", "b") } else { ("b", "a") };
                (
                    format!("fun a b => decide (¬ {} < {})", read(a), read(b)),
                    key,
                )
            });
            let answers = match &le {
                Some((le, _)) => format!("(({filtered}).toList.mergeSort ({le})).toArray"),
                None => filtered,
            };
            let (ret, body) = match &inside {
                Some(c) => (
                    format!("Option (Array {ty})"),
                    format!("if {c} then some ({answers}) else none"),
                ),
                None => (list_of(&ty, false), answers),
            };
            s.push_str(&format!(
                "def {name} (x : {class}){decl} : {ret} :=\n  {body}\n"
            ));
            // Which elements: those of the list that meet the condition.
            let meets = match &cond {
                Some(c) => format!("{v} ∈ x.{field} ∧ {c}"),
                None => format!("{v} ∈ x.{field}"),
            };
            let call = format!("x.{}{args}", lean_ident(&q.name));
            // Only the lemmas each proof uses: Lean refuses unused ones.
            let sort_lemma = if le.is_some() {
                ", List.mem_mergeSort"
            } else {
                ""
            };
            match &inside {
                None => s.push_str(&format!(
                    "\ntheorem {name}_mem {{x : {class}}}{implicit} {{{v} : {ty}}} :\n    {v} ∈ {call} ↔ {meets} := by\n  simp [{name}{sort_lemma}]\n"
                )),
                Some(_) => {
                    let simp = match sort_lemma {
                        "" => "simp".to_string(),
                        l => format!("simp [{}]", l.trim_start_matches(", ")),
                    };
                    s.push_str(&format!(
                        "\ntheorem {name}_mem {{x : {class}}}{implicit} {{answers : Array {ty}}} {{{v} : {ty}}}\n    (h : {call} = some answers) : {v} ∈ answers ↔ {meets} := by\n  unfold {name} at h\n  split at h\n  · cases h; {simp}\n  · cases h\n"
                    ));
                }
            }
            // In order, for an integer key: `omega` proves the order total
            // and transitive.
            let int_key = |key: Option<&Attribute>| {
                let t = key.map_or(&shape.list.r#type, |a| &a.r#type);
                *t == TypeRef::PrimTypeRef {
                    prim: PrimType::Int,
                }
            };
            if let Some((le, key)) = &le
                && int_key(*key)
            {
                let sorted = "exact List.pairwise_mergeSort (by intro a b c; simp; omega) (by intro a b; simp; omega) _";
                match &inside {
                    None => s.push_str(&format!(
                        "\ntheorem {name}_sorted {{x : {class}}}{implicit} :\n    ({call}).toList.Pairwise (fun a b => ({le}) a b = true) := by\n  unfold {name}\n  {sorted}\n"
                    )),
                    Some(_) => s.push_str(&format!(
                        "\ntheorem {name}_sorted {{x : {class}}}{implicit} {{answers : Array {ty}}}\n    (h : {call} = some answers) : answers.toList.Pairwise (fun a b => ({le}) a b = true) := by\n  unfold {name} at h\n  split at h\n  · cases h; {sorted}\n  · cases h\n"
                    )),
                }
            }
        }
        Ok(s)
    }
}
