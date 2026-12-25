//! Queries of the model as Firestore queries, and the indexes they need.
//!
//! A finder (`each Exposure such that …`) queries the class's collection,
//! or, for a class composed in another, every collection of that name (a
//! collection group). A query for a class over a composed list (`each note
//! of the notes such that …`) queries the subcollection of one document.
//!
//! A condition is a conjunction of comparisons of a stored value with a
//! parameter or a literal: Firestore's filters. A value of an object
//! contained once is a field of its map (`settings.level`), and a kind test
//! compares its `kind` (`elevation.kind`). A value read through an
//! association (`the kind of the instrument`, or `the kind of the
//! instrument of the exposure` in a query over a list) is copied into the
//! queried documents (`instrument__kind`), wherever they are, and kept in
//! step by the repositories: Firestore has no joins. Anything else is
//! refused, with the reason: a disjunction, a negation, arithmetic, lists,
//! optional values, a value read through two associations, a second field
//! compared by inequality, an inequality on one field and an order on
//! another (Firestore would order by the inequality's field first).

use std::collections::{BTreeMap, BTreeSet};

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::bounded::unsupported;
use qed_model::ir::{BinaryOp, Expr, Model};

use crate::{Copy, Schema, Value, py_name};

/// Where a query looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// A top-level collection.
    Collection,
    /// Every collection of that name, wherever its parents are.
    Group,
    /// The subcollection of the owner's document.
    Parent,
}

pub(crate) struct Query {
    /// The repository method (`long_exposures`).
    pub name: String,
    /// The query's name in words, for the docstring.
    pub words: String,
    pub description: Option<String>,
    /// The collection whose repository has the method.
    pub owner: usize,
    /// The collection queried.
    pub target: usize,
    pub scope: Scope,
    pub params: Vec<Value>,
    pub filters: Vec<Filter>,
    /// The field ordered by, and whether the highest come first.
    pub order: Option<(String, bool)>,
    /// The most answers given at once (`in pages of at most 50`).
    pub page: Option<i64>,
    /// The document given beside each answer (`with its run`).
    pub beside: Option<Beside>,
    /// The field given instead of the document, and whether once each.
    pub projection: Option<(String, bool)>,
    /// A disjunction, or a quantifier over the list of a referenced
    /// document: several Firestore queries whose answers are merged
    /// (`filters` is then empty).
    pub branches: Vec<crate::fanout::Branch>,
}

/// The document a reference of each answer leads to, given with it.
pub(crate) struct Beside {
    /// The answer's name in a row (`use`), and the other's, which is the
    /// reference field's (`run`).
    pub answer: String,
    pub field: String,
    pub collection: usize,
    /// The reference may be empty: nothing beside.
    pub optional: bool,
    /// The value of the other document the rows are ordered by, and whether
    /// the highest come first.
    pub key: Option<(String, bool)>,
}

#[derive(Clone)]
pub(crate) struct Filter {
    pub field: String,
    /// Firestore's operator (`==`, `>=`, …).
    pub op: &'static str,
    /// A Python expression: a parameter's name or a literal.
    pub operand: String,
}

impl Filter {
    pub(crate) fn inequality(&self) -> bool {
        self.op != "==" && self.op != "in"
    }
}

pub(crate) fn op(o: &BinaryOp, flipped: bool) -> Option<&'static str> {
    Some(match (o, flipped) {
        (BinaryOp::Eq, _) => "==",
        (BinaryOp::Ne, _) => "!=",
        (BinaryOp::Lt | BinaryOp::Earlier, false) | (BinaryOp::Gt | BinaryOp::Later, true) => "<",
        (BinaryOp::Le, false) | (BinaryOp::Ge, true) => "<=",
        (BinaryOp::Gt | BinaryOp::Later, false) | (BinaryOp::Lt | BinaryOp::Earlier, true) => ">",
        (BinaryOp::Ge, false) | (BinaryOp::Le, true) => ">=",
        _ => return None,
    })
}

pub(crate) fn conjuncts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Binary {
            op: BinaryOp::And,
            lhs,
            rhs,
        } => {
            conjuncts(lhs, out);
            conjuncts(rhs, out);
        }
        other => out.push(other),
    }
}

pub(crate) fn query(
    model: &Model,
    schema: &mut Schema,
    q: &qed_model::ir::Query,
) -> Result<Query, CartridgeError> {
    let refuse = |reason: &str| unsupported(&q.id, reason);
    if q.follows.is_some() {
        return Err(refuse(
            "a query that follows an association again and again has no Firestore form: it would read one document per step",
        ));
    }
    let (owner, target, scope) = match (&q.selects, &q.context, &q.list) {
        (Some(class), _, _) => {
            let t = schema
                .find(class)
                .ok_or_else(|| refuse("its class is not stored"))?;
            let scope = if schema.collections[t].parent.is_some() {
                Scope::Group
            } else {
                Scope::Collection
            };
            (t, t, scope)
        }
        (None, Some(context), Some(list)) => {
            let o = schema
                .find(context)
                .ok_or_else(|| refuse("its class is not stored"))?;
            let class = model.classes.iter().find(|c| &c.id == context);
            let attr = class.and_then(|c| c.attrs.iter().find(|a| &a.id == list));
            let Some(qed_model::ir::TypeRef::ClassTypeRef { target }) = attr.map(|a| &a.r#type)
            else {
                return Err(refuse(
                    "a query of a list of values reads one document: not generated yet, read the document",
                ));
            };
            let t = schema
                .find(target)
                .ok_or_else(|| refuse("its class is not stored"))?;
            (o, t, Scope::Parent)
        }
        _ => return Err(refuse("it selects nothing stored")),
    };
    let mut params = Vec::new();
    for p in &q.params {
        params.push(match &p.r#type {
            // An object (`wanted (Team)`): its document's path, compared
            // with a reference field.
            qed_model::ir::TypeRef::ClassTypeRef { target } => {
                let Some(t) = schema.find(target) else {
                    return Err(refuse(&format!(
                        "the parameter `{}`: {target} is not stored",
                        p.name
                    )));
                };
                let c = &schema.collections[t];
                let mut v = Value::plain(py_name(&p.name), crate::Kind::Reference);
                v.pattern = Some(crate::path_pattern(&schema.collections, c));
                v.target = Some(c.class.clone());
                v
            }
            _ => crate::parameter(model, &q.id, p)?,
        });
    }
    let beside = match &q.joined {
        None => None,
        Some(end) => Some(beside(schema, q, target, end).map_err(|r| refuse(&r))?),
    };
    if let Some(c) = &q.condition
        && crate::fanout::needed(c)
    {
        if beside.is_some() {
            return Err(refuse(
                "a document beside answers merged from several Firestore queries is not generated yet",
            ));
        }
        let branches = crate::fanout::branches(model, schema, q, target, c)?;
        if scope == Scope::Parent {
            return Err(refuse(
                "a disjunction or a quantifier over another document's list is answered for finders only",
            ));
        }
        if q.projection.is_some() {
            return Err(refuse(
                "a projection of answers merged from several Firestore queries is not generated yet",
            ));
        }
        let order = match &q.ordering {
            None => None,
            Some(o) => {
                let field = o.key.as_deref().and_then(|id| {
                    schema.collections[target]
                        .fields
                        .iter()
                        .find(|f| f.id == id)
                });
                match field {
                    Some(f) if !f.value.optional && !f.value.list => {
                        Some((f.value.name.clone(), o.descending))
                    }
                    _ => {
                        return Err(refuse(
                            "it is ordered by an optional value, a list or something not stored",
                        ));
                    }
                }
            }
        };
        return Ok(Query {
            name: py_name(&q.name),
            words: py_name(&q.name).replace('_', " "),
            description: q.description.as_deref().map(crate::one_line),
            owner,
            target,
            scope,
            params,
            filters: Vec::new(),
            order,
            page: q.page,
            beside: None,
            projection: None,
            branches,
        });
    }
    let mut filters = Vec::new();
    if let Some(c) = &q.condition {
        let mut parts = Vec::new();
        conjuncts(c, &mut parts);
        for part in parts {
            filters.push(filter(model, schema, q, target, part)?);
        }
    }
    let unequal: BTreeSet<&str> = filters
        .iter()
        .filter(|f| f.inequality())
        .map(|f| f.field.as_str())
        .collect();
    if unequal.len() > 1 {
        return Err(refuse(
            "it compares two fields by inequality: Firestore filters one field by range (write one of them as an equality)",
        ));
    }
    let field_of = |id: &str| {
        schema.collections[target]
            .fields
            .iter()
            .find(|f| f.id == id)
            .map(|f| &f.value)
    };
    let mut order = match &q.ordering {
        None => None,
        // By a value of the document beside: sorted once both are read.
        Some(o) if o.end.is_some() => None,
        Some(o) => {
            let Some(v) = o.key.as_deref().and_then(field_of) else {
                return Err(refuse("it is ordered by something not stored"));
            };
            if v.optional || v.list {
                return Err(refuse(
                    "it is ordered by an optional value or a list: Firestore leaves out documents without the value",
                ));
            }
            Some((v.name.clone(), o.descending))
        }
    };
    if let (Some((key, _)), Some(field)) = (&order, unequal.first())
        && key != field
    {
        return Err(refuse(&format!(
            "it filters `{field}` by inequality and is ordered by `{key}`: Firestore orders by `{field}` first"
        )));
    }
    if order.is_none()
        && let Some(field) = unequal.first()
    {
        // Firestore orders by the inequality's field; say so.
        order = Some((field.to_string(), false));
    }
    let projection = match &q.projection {
        None => None,
        Some(id) => {
            let Some(v) = field_of(id) else {
                return Err(refuse("it gives a value that is not stored"));
            };
            if q.distinct && order.is_none() {
                // Distinct values come in their own order, as services give them.
                order = Some((v.name.clone(), false));
            }
            Some((v.name.clone(), q.distinct))
        }
    };
    Ok(Query {
        name: py_name(&q.name),
        words: py_name(&q.name).replace('_', " "),
        description: q.description.as_deref().map(crate::one_line),
        owner,
        target,
        scope,
        params,
        filters,
        order,
        page: q.page,
        beside,
        projection,
        branches: Vec::new(),
    })
}

/// The document beside each answer of a query, by the reference that leads
/// to it.
fn beside(
    schema: &Schema,
    q: &qed_model::ir::Query,
    target: usize,
    end: &str,
) -> Result<Beside, String> {
    if q.page.is_some() {
        return Err("a document beside answers in pages is not generated yet".into());
    }
    let c = &schema.collections[target];
    let Some((f, collection)) = c
        .fields
        .iter()
        .find(|f| f.id == end)
        .and_then(|f| Some((f, f.reference?)))
    else {
        return Err(format!("{end} is not a reference its answers hold"));
    };
    let key = match &q.ordering {
        Some(o) if o.end.is_some() => {
            let k = schema.collections[collection]
                .fields
                .iter()
                .find(|f| Some(&f.id) == o.key.as_ref())
                .ok_or("it is ordered by something not stored")?;
            if k.value.optional || k.value.list {
                return Err("it is ordered by an optional value or a list".into());
            }
            Some((k.value.name.clone(), o.descending))
        }
        _ => None,
    };
    let answer = q.element.as_deref().unwrap_or(&c.class);
    let answer = py_name(answer);
    if answer == f.value.name {
        return Err(format!(
            "its answers and what is beside them are both named `{answer}`"
        ));
    }
    Ok(Beside {
        answer,
        field: f.value.name.clone(),
        collection,
        optional: f.value.optional,
        key,
    })
}

/// One comparison as a filter.
pub(crate) fn filter(
    model: &Model,
    schema: &mut Schema,
    q: &qed_model::ir::Query,
    target: usize,
    e: &Expr,
) -> Result<Filter, CartridgeError> {
    let refuse = |reason: String| unsupported(&q.id, reason);
    if let Expr::KindTest { value, kind } = e {
        let held = stored(schema, q, target, value)?;
        let Some(v) = held.filter(|v| v.kind == crate::Kind::Union) else {
            return Err(refuse(
                "a kind test filters an object contained once in the queried documents".into(),
            ));
        };
        let kinds: Vec<String> = crate::embedded::concrete(model, kind)
            .iter()
            .map(|k| crate::python::lit(k))
            .collect();
        return Ok(Filter {
            field: format!("{}.kind", v.name),
            op: if kinds.len() == 1 { "==" } else { "in" },
            operand: if kinds.len() == 1 {
                kinds[0].clone()
            } else {
                format!("[{}]", kinds.join(", "))
            },
        });
    }
    let Expr::Binary { op: o, lhs, rhs } = e else {
        return Err(refuse(
            "its condition is not a comparison of a stored value with a value: Firestore filters compare a field with a value"
                .into(),
        ));
    };
    if matches!(o, BinaryOp::Or) {
        return Err(refuse(
            "a disjunction (`or`) inside a conjunction is not translated to Firestore filters: write the condition as `… or …`, whose branches are queried apart and merged"
                .into(),
        ));
    }
    let (field, value, flipped) = match (
        stored(schema, q, target, lhs)?,
        stored(schema, q, target, rhs)?,
    ) {
        (Some(f), None) => (f, rhs, false),
        (None, Some(f)) => (f, lhs, true),
        _ => {
            return Err(refuse(
                "a comparison compares one stored value with a parameter or a literal".into(),
            ));
        }
    };
    let Some(op) = op(o, flipped) else {
        return Err(refuse("arithmetic is not a Firestore filter".into()));
    };
    if op == "!=" && field.kind == crate::Kind::Reference && field.optional {
        return Err(refuse(format!(
            "`{}` may be absent: Firestore's `!=` leaves out the documents without it, which differ from every object in the model",
            field.name
        )));
    }
    let operand = operand(model, q, &field, value)?;
    Ok(Filter {
        field: field.name,
        op,
        operand,
    })
}

/// What a stored value is compared with: a parameter or a literal, as a
/// Python expression.
pub(crate) fn operand(
    model: &Model,
    q: &qed_model::ir::Query,
    field: &Value,
    value: &Expr,
) -> Result<String, CartridgeError> {
    let refuse = |reason: String| unsupported(&q.id, reason);
    Ok(match value {
        Expr::ParamRef { name } if q.element.as_deref() != Some(name.as_str()) => {
            if !q.params.iter().any(|p| &p.name == name) {
                return Err(refuse(format!("`{name}` is not a parameter")));
            }
            // A date is stored as its text: compared as text, in order.
            if field.kind == crate::Kind::Date {
                format!("{}.isoformat()", py_name(name))
            } else {
                py_name(name)
            }
        }
        lit => crate::marks::literal(model, lit, field.decimals).ok_or_else(|| {
            refuse("a filter compares with a parameter or a literal, not a computed value".into())
        })?,
    })
}

/// The stored field an operand reads, when it reads one: an attribute of
/// the queried document, or a value of a referenced one (copied).
fn stored(
    schema: &mut Schema,
    q: &qed_model::ir::Query,
    target: usize,
    e: &Expr,
) -> Result<Option<Value>, CartridgeError> {
    let refuse = |reason: String| unsupported(&q.id, reason);
    if let Expr::Member { object, attr } = e
        && let Some(whole) = stored(schema, q, target, object).ok().flatten()
        && matches!(whole.kind, crate::Kind::Object | crate::Kind::Union)
    {
        // `the level of the settings`: a field of the map, by its path.
        check_filterable(&whole).map_err(refuse)?;
        let Some(f) = schema
            .parts
            .iter()
            .filter(|p| whole.parts.contains(&p.shape))
            .flat_map(|p| &p.fields)
            .find(|f| &f.id == attr)
        else {
            return Err(refuse(format!("{attr} is not stored in {}", whole.name)));
        };
        // A field of some kinds only: the gate has the condition test the
        // kind first, and Firestore leaves out the maps without the field.
        check_filterable(&f.value).map_err(refuse)?;
        let mut v = f.value.clone();
        v.name = format!("{}.{}", whole.name, v.name);
        return Ok(Some(v));
    }
    let attr = match e {
        // An end to one object (`the team`): the reference field, the
        // referred document's path. Firestore's `==` leaves out documents
        // without it, as the model compares an absent end (equal to no
        // object); its `!=` would leave them out too, where the model has
        // them differ from every object: refused below.
        Expr::Linked { end } => {
            let Some(f) = schema.collections[target]
                .fields
                .iter()
                .find(|f| &f.id == end && f.reference.is_some())
            else {
                return Err(refuse(format!(
                    "{end} is not a reference the queried documents hold"
                )));
            };
            return Ok(Some(f.value.clone()));
        }
        Expr::AttrRef { attr } => attr,
        Expr::Member { object, attr } if is_element(q, object) => attr,
        // `the kind of the instrument` in a finder, `the code of the
        // hypothesis of the use` in a query over a list: a value of the
        // document one reference of the element leads to.
        Expr::Member { object, attr } => {
            let end = match object.as_ref() {
                Expr::Linked { end } => end,
                Expr::LinkedFrom { end, object } if is_element(q, object) => end,
                Expr::Member { object, attr: end } if is_element(q, object) => end,
                _ => {
                    return Err(refuse(
                        "a value read through more than one association is not copied yet: a copy of a copy would have to be kept in step at every step".into(),
                    ));
                }
            };
            return copy(schema, q, target, end, attr).map(Some);
        }
        Expr::ParamRef { .. }
        | Expr::IntLit { .. }
        | Expr::DecimalLit { .. }
        | Expr::BoolLit { .. }
        | Expr::StringLit { .. }
        | Expr::EnumLit { .. } => return Ok(None),
        Expr::Unary { operand, .. } if matches!(operand.as_ref(), Expr::IntLit { .. }) => {
            return Ok(None);
        }
        _ => {
            return Err(refuse(
                "a filter compares a stored value with a parameter or a literal, not a computed value"
                    .into(),
            ));
        }
    };
    let Some(f) = schema.collections[target]
        .fields
        .iter()
        .find(|f| &f.id == attr)
    else {
        return Err(refuse(format!(
            "{attr} is not stored in the queried documents"
        )));
    };
    check_filterable(&f.value).map_err(refuse)?;
    Ok(Some(f.value.clone()))
}

/// Whether an expression is the element a query ranges over (`the use`).
fn is_element(q: &qed_model::ir::Query, e: &Expr) -> bool {
    matches!(e, Expr::ParamRef { name } if q.element.as_deref() == Some(name.as_str()))
}

pub(crate) fn check_filterable(v: &Value) -> Result<(), String> {
    if v.list {
        return Err(format!(
            "`{}` is a list: membership is not a filter yet",
            v.name
        ));
    }
    if v.optional {
        return Err(format!(
            "`{}` is optional: Firestore's comparisons leave out documents without it, which the model's do not",
            v.name
        ));
    }
    Ok(())
}

/// A value of the document an association end refers to, copied into the
/// queried documents.
fn copy(
    schema: &mut Schema,
    q: &qed_model::ir::Query,
    target: usize,
    end: &str,
    attr: &str,
) -> Result<Value, CartridgeError> {
    let refuse = |reason: String| unsupported(&q.id, reason);
    let Some(reference) = schema.collections[target]
        .fields
        .iter()
        .find(|f| f.id == end && f.reference.is_some())
    else {
        return Err(refuse(format!(
            "{end} is not a reference the queried documents hold"
        )));
    };
    if reference.value.optional {
        return Err(refuse(format!(
            "{end} may be absent: a copy of a value of no object is not filtered yet"
        )));
    }
    let source = reference.reference.expect("a reference");
    let reference_name = reference.value.name.clone();
    let Some(read) = schema.collections[source]
        .fields
        .iter()
        .find(|f| f.id == attr)
    else {
        return Err(refuse(format!("{attr} is not stored")));
    };
    if read.reference.is_some() {
        return Err(refuse(format!("{attr} is a reference: not copied")));
    }
    check_filterable(&read.value).map_err(refuse)?;
    let mut value = read.value.clone();
    let attr_name = value.name.clone();
    value.name = format!("{reference_name}__{attr_name}");
    let c = &mut schema.collections[target];
    if !c.copies.iter().any(|x| x.field == value.name) {
        c.copies.push(Copy {
            field: value.name.clone(),
            reference: reference_name,
            source,
            attr: attr_name,
        });
    }
    Ok(value)
}

/// The fields a query reads by index, with their order: its equalities
/// (by name), then the order it is given in (an inequality's field
/// included) and, highest first, the documents' path.
pub(crate) fn index_fields(
    filters: &[Filter],
    order: &Option<(String, bool)>,
) -> Vec<(String, &'static str)> {
    let mut fields: Vec<(String, &'static str)> = filters
        .iter()
        .filter(|f| !f.inequality())
        .map(|f| f.field.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|f| order.as_ref().is_none_or(|(k, _)| k != f))
        .map(|f| (f, "ASCENDING"))
        .collect();
    if let Some((key, descending)) = order {
        fields.push((
            key.clone(),
            if *descending {
                "DESCENDING"
            } else {
                "ASCENDING"
            },
        ));
        if *descending {
            // Equal keys keep the documents' order, as on every target.
            fields.push(("__name__".into(), "ASCENDING"));
        }
    }
    fields
}

/// Whether a query needs a composite index: an equality with an order (or
/// an inequality, which orders), or several orders. Equalities alone are
/// served by merging single-field indexes.
pub(crate) fn needs_composite(filters: &[Filter], order: &Option<(String, bool)>) -> bool {
    let orders = usize::from(order.is_some())
        + usize::from(order.as_ref().is_some_and(|(_, descending)| *descending));
    let fields = index_fields(filters, order).len();
    orders > 1 || (orders == 1 && fields > 1)
}

/// The Firestore queries a query of the model runs: the collection, where
/// it looks, the filters and the order. A query merged from several
/// (`crate::fanout`) runs each without an order (the answers are sorted in
/// memory), unless it gives pages: the documents looked up, then the queried
/// ones by `in`.
type Read = (usize, Scope, Vec<Filter>, Option<(String, bool)>);

fn reads(q: &Query) -> Vec<Read> {
    if q.branches.is_empty() {
        return vec![(q.target, q.scope, q.filters.clone(), q.order.clone())];
    }
    let mut out = Vec::new();
    // A page takes the first answers of each query, so each is ordered.
    let order = q.page.and(q.order.clone());
    for b in &q.branches {
        match &b.lookup {
            None => out.push((q.target, q.scope, b.filters.clone(), order.clone())),
            Some(l) => {
                out.push((l.collection, l.scope, b.filters.clone(), None));
                let chunk = Filter {
                    field: l.reference.clone(),
                    op: "in",
                    operand: "chunk".into(),
                };
                out.push((q.target, q.scope, vec![chunk], order.clone()));
            }
        }
    }
    out
}

fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Group => "COLLECTION_GROUP",
        Scope::Collection | Scope::Parent => "COLLECTION",
    }
}

/// `firestore.indexes.json`: the composite indexes of the queries, and the
/// collection-group single-field indexes that queries across parents and
/// the checks on references need, sorted and without repeats.
pub(crate) fn indexes(schema: &Schema) -> String {
    use serde_json::{Value as J, json};
    let mut composite = BTreeSet::new();
    let mut single: BTreeMap<(String, String), BTreeSet<&'static str>> = BTreeMap::new();
    for (target, scope, filters, order) in schema.queries.iter().flat_map(reads) {
        let group = schema.collections[target].name.clone();
        let fields = index_fields(&filters, &order);
        if needs_composite(&filters, &order) {
            composite.insert((group, scope_name(scope), fields));
        } else if scope == Scope::Group {
            // Automatic single-field indexes serve one collection only.
            for (f, order) in fields {
                single.entry((group.clone(), f)).or_default().insert(order);
            }
        }
    }
    // The store looks a reference up across parents: when a document is
    // deleted (is it referred to?) and when a copied value changes (which
    // documents copy it?). A reference held in a top-level collection is
    // served by its automatic index.
    for i in 0..schema.collections.len() {
        for (j, f) in schema.referrers(i) {
            if schema.collections[j].parent.is_some() {
                single
                    .entry((schema.collections[j].name.clone(), f.value.name.clone()))
                    .or_default()
                    .insert("ASCENDING");
            }
        }
    }
    let indexes: Vec<J> = composite
        .into_iter()
        .map(|(group, scope, fields)| {
            json!({
                "collectionGroup": group,
                "queryScope": scope,
                "fields": fields
                    .into_iter()
                    .map(|(f, o)| json!({"fieldPath": f, "order": o}))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    let overrides: Vec<J> = single
        .into_iter()
        .map(|((group, field), orders)| {
            // An override replaces the field's automatic indexes: keep them.
            let mut each = vec![
                json!({"order": "ASCENDING", "queryScope": "COLLECTION"}),
                json!({"order": "DESCENDING", "queryScope": "COLLECTION"}),
                json!({"arrayConfig": "CONTAINS", "queryScope": "COLLECTION"}),
            ];
            for o in orders {
                each.push(json!({"order": o, "queryScope": "COLLECTION_GROUP"}));
            }
            json!({"collectionGroup": group, "fieldPath": field, "indexes": each})
        })
        .collect();
    let doc = json!({"indexes": indexes, "fieldOverrides": overrides});
    let mut text = serde_json::to_string_pretty(&doc).expect("JSON");
    text.push('\n');
    text
}
