//! Queries answered by several Firestore queries, merged: Firestore has no
//! joins and no disjunction over different fields.
//!
//! A finder whose condition is a disjunction, or quantifies over the list of
//! a referenced document (`there is a member of the members of the team such
//! that the user of the member is equal to the wanted`), is split into its
//! branches, each one Firestore query or two:
//!
//! - a conjunction of filters on the queried documents: one query;
//! - values of the document one reference leads to (`the user of the space
//!   is equal to the wanted`): the referenced documents that match, then the
//!   queried documents whose reference is one of their paths (`in`, at most
//!   30 values a query);
//! - a quantifier over a list of objects of that document, stored as its
//!   subcollection: the elements that match, across every parent (a
//!   collection group), their parents' paths, then the queried documents by
//!   `in` as above.
//!
//! The answers are merged by path, each once, and sorted in memory as the
//! query is ordered (by path when it is not), so the sub-queries need no
//! composite index (`contract.chunks`, `contract.merged`). A query in pages
//! takes the first answers of each, one more than the page: the first of the
//! whole are among them, and each sub-query then needs the order's index.

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::bounded::unsupported;
use qed_model::ir::{BinaryOp, Expr, Model, TypeRef};

use crate::layout::{self, Py};
use crate::python::{lit, wrapped};
use crate::queries::{Filter, Query, Scope, check_filterable, conjuncts, filter, op, operand};
use crate::{Collection, Schema};

/// One branch of a disjunction.
pub(crate) struct Branch {
    /// The documents looked up first; none: `filters` are on the queried
    /// documents.
    pub lookup: Option<Lookup>,
    /// The filters of the one query the branch runs, or of the lookup.
    pub filters: Vec<Filter>,
}

/// The documents whose paths the queried documents' reference must hold.
pub(crate) struct Lookup {
    /// The reference field of the queried documents (`team`).
    pub reference: String,
    /// The collection searched (`members`, `personal_spaces`).
    pub collection: usize,
    pub scope: Scope,
    /// The referenced documents are the parents of those found (the team of
    /// a member), not those found.
    pub parent: bool,
}

/// Whether a finder's condition needs several queries.
pub(crate) fn needed(c: &Expr) -> bool {
    matches!(
        c,
        Expr::Binary {
            op: BinaryOp::Or,
            ..
        } | Expr::ElementsOf { .. }
    )
}

fn disjuncts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Binary {
            op: BinaryOp::Or,
            lhs,
            rhs,
        } => {
            disjuncts(lhs, out);
            disjuncts(rhs, out);
        }
        other => out.push(other),
    }
}

/// The branches of a finder's condition.
pub(crate) fn branches(
    model: &Model,
    schema: &mut Schema,
    q: &qed_model::ir::Query,
    target: usize,
    c: &Expr,
) -> Result<Vec<Branch>, CartridgeError> {
    let mut parts = Vec::new();
    disjuncts(c, &mut parts);
    parts
        .into_iter()
        .map(|d| branch(model, schema, q, target, d))
        .collect()
}

fn branch(
    model: &Model,
    schema: &mut Schema,
    q: &qed_model::ir::Query,
    target: usize,
    d: &Expr,
) -> Result<Branch, CartridgeError> {
    let refuse = |reason: String| unsupported(&q.id, reason);
    if let Expr::ElementsOf {
        all,
        var,
        object,
        list,
        body,
    } = d
    {
        if *all {
            return Err(refuse(
                "`for each` over the list of another document has no Firestore form: it would read every element".into(),
            ));
        }
        let Expr::Linked { end } = object.as_ref() else {
            return Err(refuse(
                "a quantifier over a list reads the list of the document one reference of the queried documents leads to".into(),
            ));
        };
        let (reference, owner) = reference(schema, q, target, end)?;
        let class = &schema.collections[owner].class;
        let element = model
            .classes
            .iter()
            .find(|c| &c.name == class)
            .and_then(|c| c.attrs.iter().find(|a| &a.id == list))
            .and_then(|a| match &a.r#type {
                TypeRef::ClassTypeRef { target } => schema.find(target),
                _ => None,
            });
        let Some(e) = element.filter(|e| schema.collections[*e].parent == Some(owner)) else {
            return Err(refuse(format!(
                "{list} is not stored as a subcollection of {class}: a quantifier over a list of values is not a Firestore query"
            )));
        };
        let read = |x: &Expr| match x {
            Expr::Member { object, attr } if matches!(object.as_ref(), Expr::ParamRef { name } if name == var) => {
                Some(attr.clone())
            }
            _ => None,
        };
        let mut parts = Vec::new();
        conjuncts(body, &mut parts);
        let filters = parts
            .into_iter()
            .map(|p| lookup_filter(model, q, &schema.collections[e], &read, p))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(Branch {
            lookup: Some(Lookup {
                reference,
                collection: e,
                scope: Scope::Group,
                parent: true,
            }),
            filters,
        });
    }
    let mut parts = Vec::new();
    conjuncts(d, &mut parts);
    // Values of one referenced document only: looked up there.
    if let Some(end) = parts.first().and_then(|p| linked_end(p))
        && parts.iter().all(|p| linked_end(p) == Some(end))
    {
        let (reference, owner) = reference(schema, q, target, end)?;
        let read = |x: &Expr| match x {
            Expr::Member { object, attr } if matches!(object.as_ref(), Expr::Linked { end: e } if e == end) => {
                Some(attr.clone())
            }
            _ => None,
        };
        let filters = parts
            .into_iter()
            .map(|p| lookup_filter(model, q, &schema.collections[owner], &read, p))
            .collect::<Result<Vec<_>, _>>()?;
        let scope = if schema.collections[owner].parent.is_some() {
            Scope::Group
        } else {
            Scope::Collection
        };
        return Ok(Branch {
            lookup: Some(Lookup {
                reference,
                collection: owner,
                scope,
                parent: false,
            }),
            filters,
        });
    }
    let filters = parts
        .into_iter()
        .map(|p| filter(model, schema, q, target, p))
        .collect::<Result<Vec<_>, _>>()?;
    let unequal: std::collections::BTreeSet<&str> = filters
        .iter()
        .filter(|f| f.inequality())
        .map(|f| f.field.as_str())
        .collect();
    if unequal.len() > 1 {
        return Err(refuse(
            "a branch compares two fields by inequality: Firestore filters one field by range"
                .into(),
        ));
    }
    Ok(Branch {
        lookup: None,
        filters,
    })
}

/// The end whose document a comparison reads (`the user of the space`).
fn linked_end(e: &Expr) -> Option<&str> {
    let Expr::Binary { lhs, rhs, .. } = e else {
        return None;
    };
    [lhs, rhs].into_iter().find_map(|x| match x.as_ref() {
        Expr::Member { object, .. } => match object.as_ref() {
            Expr::Linked { end } => Some(end.as_str()),
            _ => None,
        },
        _ => None,
    })
}

/// The reference field of the queried documents for an end, and the
/// collection it refers to.
fn reference(
    schema: &Schema,
    q: &qed_model::ir::Query,
    target: usize,
    end: &str,
) -> Result<(String, usize), CartridgeError> {
    schema.collections[target]
        .fields
        .iter()
        .find(|f| f.id == end)
        .and_then(|f| Some((f.value.name.clone(), f.reference?)))
        .ok_or_else(|| {
            unsupported(
                &q.id,
                format!("{end} is not a reference the queried documents hold"),
            )
        })
}

/// A comparison of a value of the looked-up documents with a parameter or
/// a literal.
fn lookup_filter(
    model: &Model,
    q: &qed_model::ir::Query,
    c: &Collection,
    read: &dyn Fn(&Expr) -> Option<String>,
    e: &Expr,
) -> Result<Filter, CartridgeError> {
    let refuse = |reason: String| unsupported(&q.id, reason);
    let Expr::Binary { op: o, lhs, rhs } = e else {
        return Err(refuse(format!(
            "a condition on the {} documents looked up is a comparison of one of their values with a parameter or a literal",
            c.name
        )));
    };
    let (attr, value, flipped) = match (read(lhs), read(rhs)) {
        (Some(a), None) => (a, rhs, false),
        (None, Some(a)) => (a, lhs, true),
        _ => {
            return Err(refuse(
                "a comparison compares one stored value with a parameter or a literal".into(),
            ));
        }
    };
    let Some(f) = c
        .fields
        .iter()
        .find(|f| f.id == attr && f.reference.is_none())
    else {
        return Err(refuse(format!(
            "{attr} is not a value stored in {}",
            c.name
        )));
    };
    check_filterable(&f.value).map_err(refuse)?;
    let Some(op) = op(o, flipped) else {
        return Err(refuse("arithmetic is not a Firestore filter".into()));
    };
    Ok(Filter {
        field: f.value.name.clone(),
        op,
        operand: operand(model, q, &f.value, value)?,
    })
}

/// The body of the repository method of a merged query, after its
/// parameters are checked.
pub(crate) fn body(s: &Schema, q: &Query) -> String {
    let t = &s.collections[q.target];
    let mut out = String::from("        found: dict[str, Any] = {}\n");
    let from = |c: &Collection, scope: Scope| -> String {
        let head = if scope == Scope::Group {
            "query = client.collection_group"
        } else {
            "query = client.collection"
        };
        wrapped("        ", head, &[lit(&c.name)])
    };
    let wheres = |filters: &[Filter], indent: &str| -> String {
        let mut out = String::new();
        for f in filters {
            let filter = layout::call(
                "FieldFilter",
                vec![
                    lit(&f.field).into(),
                    lit(f.op).into(),
                    f.operand.clone().into(),
                ],
            );
            let call = layout::call("query.where", vec![layout::keyword("filter", filter)]);
            out.push_str(&layout::statement(indent, "query = ", &call));
        }
        out
    };
    let keep = |indent: &str| -> String {
        let ordered = crate::store::first(s, q, indent);
        let pairs = layout::call_for(
            "found.update",
            Py::from("(snap.reference.path, snap)".to_string()),
            "snap in query.stream()",
        );
        ordered + &layout::statement(indent, "", &pairs)
    };
    for b in &q.branches {
        match &b.lookup {
            None => {
                out.push_str(&client(t));
                out.push_str(&from(t, q.scope));
                out.push_str(&wheres(&b.filters, "        "));
                out.push_str(&keep("        "));
            }
            Some(l) => {
                let c = &s.collections[l.collection];
                out.push_str(&client(c));
                out.push_str(&from(c, l.scope));
                out.push_str(&wheres(&b.filters, "        "));
                let path = if l.parent {
                    "snap.reference.parent.parent.path"
                } else {
                    "snap.reference.path"
                };
                let owners = layout::list_for(Py::from(path.to_string()), "snap in query.stream()");
                out.push_str(&layout::statement("        ", "owners = ", &owners));
                out.push_str(&client(t));
                out.push_str("        for chunk in contract.chunks(owners):\n");
                let head = if q.scope == Scope::Group {
                    "query = client.collection_group"
                } else {
                    "query = client.collection"
                };
                out.push_str(&wrapped("            ", head, &[lit(&t.name)]));
                let chunk = Filter {
                    field: l.reference.clone(),
                    op: "in",
                    operand: "chunk".into(),
                };
                out.push_str(&wheres(&[chunk], "            "));
                out.push_str(&keep("            "));
            }
        }
    }
    let (key, descending) = match &q.order {
        Some((key, descending)) => (lit(key), *descending),
        None => ("None".to_string(), false),
    };
    let flag = if descending { "True" } else { "False" };
    let args = vec!["found".to_string(), key, format!("descending={flag}")];
    let merged = layout::call("contract.merged", args.into_iter().map(Py::from).collect());
    out.push_str(&layout::statement("        ", "answers = ", &merged));
    if q.page.is_some() {
        out.push_str(&crate::store::page(s, q, "answers"));
        return out;
    }
    let wrap = layout::call(
        "_wrap",
        vec![
            format!("model.{}", t.shape).into(),
            t.class.clone().into(),
            "snap".into(),
        ],
    );
    let values = layout::list_for(wrap, "snap in answers");
    out.push_str(&layout::statement("        ", "return ", &values));
    out
}

/// The client of the database, once the caller may read the class.
fn client(c: &Collection) -> String {
    wrapped(
        "        ",
        "client = self._store.client",
        &[lit(&c.class), lit("read")],
    )
}
