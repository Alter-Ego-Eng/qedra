//! Queries of the model in the service (step 24). A finder (`each Order
//! such that …`) is SQL in `store.rs`: its condition becomes the `WHERE`
//! clause, its projection the selected column. A query of a list of a class
//! is a method of the class in `model.rs`: a Rust iterator over the list.
//! Each answers a GET route of the platform model; parameters come from the
//! query string, or from the body of a POST when one is personal data, and
//! are refused outside their ranges.

use qed_cartridge_api::rust::{self, Scope, Ty};
use qed_cartridge_api::rust_layout::{self, Doc};
use qed_cartridge_api::{CartridgeError, doc};
use qed_cartridge_sql_postgres::{SqlScope, quote};
use qed_model::ir::{Parameter, Query};

use crate::domain::{ClassScope, ClassView, View, outside, prim_type, range_message, unsupported};
use crate::layout::{self, CALL, WIDTH};

/// The queries a class answers: those that select it or read one of its
/// lists.
pub fn of<'v>(view: &'v View<'_>, c: &ClassView<'_>) -> Vec<&'v Query> {
    view.model
        .queries
        .iter()
        .filter(|q| {
            q.selects.as_deref() == Some(c.class.id.as_str())
                || q.context.as_deref() == Some(c.class.id.as_str())
        })
        .collect()
}

/// `OrderLargeOrders`: the parameters of a query.
pub fn params_name(c: &ClassView<'_>, q: &Query) -> String {
    format!("{}{}", c.name, rust::pascal(&q.name))
}

/// `order_query_large_orders`: the store function and the handler.
pub fn function(c: &ClassView<'_>, q: &Query) -> String {
    format!("{}_query_{}", c.var, rust::snake(&q.name))
}

/// `large_orders`: the method of a query of a list.
fn method(q: &Query) -> String {
    rust::ident(&rust::snake(&q.name))
}

/// Whether a query's parameters are in the body of its request, not in its
/// address, which servers and proxies log: one of them is personal data.
pub fn in_body(q: &Query) -> bool {
    q.params.iter().any(|p| p.sensitivity.is_some())
}

fn checked(q: &Query) -> bool {
    q.params.iter().any(crate::formats::checked)
}

fn param_ident(p: &Parameter) -> String {
    rust::ident(&rust::snake(&p.name))
}

/// The Rust type of a query's parameter: a value's, or for an object of a
/// stored class (`wanted (Team)`) in a finder, its id (`?wanted=<uuid>`),
/// compared with the foreign key of an end in SQL.
fn param_type(view: &View<'_>, q: &Query, p: &Parameter) -> Result<String, CartridgeError> {
    if let Some((ty, _)) = prim_type(view.model, &p.r#type) {
        return Ok(ty);
    }
    let qed_model::ir::TypeRef::ClassTypeRef { target } = &p.r#type else {
        unreachable!("values have Rust types")
    };
    if q.selects.is_none() || q.follows.is_some() {
        return Err(unsupported(
            &q.id,
            format!(
                "the parameter {} is an object: services compare objects given as parameters in a finder's condition only (\"each Project such that the team is equal to the {}\")",
                p.name, p.name
            ),
        ));
    }
    if !view.classes.iter().any(|c| &c.class.id == target) {
        return Err(unsupported(
            &q.id,
            format!("the parameter {}: {target} is not stored", p.name),
        ));
    }
    Ok("Uuid".to_string())
}

/// What a query answers, as a Rust type: the class, a projected value or
/// an element of the list.
pub fn item_type(view: &View<'_>, c: &ClassView<'_>, q: &Query) -> Result<String, CartridgeError> {
    let attr = q.projection.as_ref().or(q.list.as_ref());
    match attr {
        None => Ok(c.name.clone()),
        Some(id) => {
            let f = c
                .fields
                .iter()
                .find(|f| f.attr.is_some_and(|a| &a.id == id))
                .ok_or_else(|| unsupported(&q.id, format!("{id} is not stored")))?;
            let a = f.attr.expect("found by its attribute");
            prim_type(view.model, &a.r#type)
                .map(|(t, _)| t)
                .ok_or_else(|| unsupported(&q.id, "a list of objects is not a value"))
        }
    }
}

/// The parameter types and their checks (`model.rs`), and the method of a
/// query of a list.
pub fn model_part(view: &View<'_>, c: &ClassView<'_>) -> Result<String, CartridgeError> {
    let mut s = String::new();
    let mut methods = String::new();
    for q in of(view, c) {
        if !q.params.is_empty() {
            s.push_str(&format!(
                "\n/// The parameters of the query `{}`.\n#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\npub struct {} {{\n",
                crate::domain::tuml_words(&q.name),
                params_name(c, q)
            ));
            for p in &q.params {
                let ty = param_type(view, q, p)?;
                s.push_str(&format!("    pub {}: {ty},\n", param_ident(p)));
            }
            s.push_str("}\n");
        }
        if checked(q) {
            s.push_str(&format!(
                "\nimpl {} {{\n    /// Refuse parameters outside their ranges.\n    pub fn check(&self) -> Result<(), Refusal> {{\n",
                params_name(c, q)
            ));
            for p in &q.params {
                let name = param_ident(p);
                let mut checks = match (&p.range, p.length) {
                    (Some(r), _) => vec![(
                        outside(
                            r,
                            &p.r#type,
                            &format!("&self.{name}"),
                            &format!("self.{name}"),
                        ),
                        range_message(&p.name, r),
                    )],
                    (None, Some(n)) => vec![(
                        Doc::atom(format!("self.{name}.chars().count() > {n}")),
                        format!(
                            "the {} must have at most {n} characters",
                            crate::domain::tuml_words(&p.name)
                        ),
                    )],
                    (None, None) => Vec::new(),
                };
                checks.extend(
                    crate::formats::text_checks(
                        &format!("self.{name}.as_str()"),
                        p.minimum_length,
                        p.format.as_deref(),
                        &crate::domain::tuml_words(&p.name),
                    )
                    .into_iter()
                    .map(|(test, message)| (Doc::atom(test), message)),
                );
                for (test, message) in checks {
                    s.push_str(&rust_layout::if_head(8, &test));
                    let call = layout::list(
                        12,
                        "return refuse(",
                        &[rust::string(&q.id), rust::string(&message)],
                        ");",
                        CALL,
                    );
                    s.push_str(&format!("            {call}\n        }}\n"));
                }
            }
            s.push_str("        Ok(())\n    }\n}\n");
        }
        if q.list.is_some() {
            methods.push_str(&list_method(view, c, q)?);
        }
    }
    if !methods.is_empty() {
        s.push_str(&format!("\nimpl {} {{", c.name));
        s.push_str(&methods);
        s.push_str("}\n");
    }
    Ok(s)
}

/// Names in the condition of a query of a list: the class's values, the
/// parameters (`params.floor`) and the element.
struct ListScope<'s, 'v, 'a> {
    class: &'s ClassScope<'v, 'a>,
    element: &'s str,
    element_ty: Ty,
    params: &'s [Parameter],
    model: &'a qed_model::ir::Model,
}

impl Scope for ListScope<'_, '_, '_> {
    fn attr(&self, id: &str) -> Option<(String, Ty)> {
        self.class.attr(id)
    }
    fn list(&self, id: &str) -> Option<(String, Ty)> {
        self.class.list(id)
    }
    fn param(&self, name: &str) -> Option<(String, Ty)> {
        if name == self.element {
            return Some((rust::ident(&rust::snake(name)), self.element_ty.clone()));
        }
        match self.params.iter().find(|p| p.name == name) {
            Some(p) => {
                let (_, ty) = prim_type(self.model, &p.r#type)?;
                Some((format!("params.{}", param_ident(p)), ty))
            }
            // A value of another object (step 28d): the argument loaded.
            None => self.class.param(name),
        }
    }
    fn literal(&self, id: &str) -> Option<(String, String)> {
        self.class.literal(id)
    }
    fn call(&self, id: &str) -> Option<(String, Ty)> {
        self.class.call(id)
    }
    fn optional(&self, input: &str) -> Option<rust::Optional> {
        self.class.optional(input)
    }
}

/// The objects the condition of a query of a list reads, through
/// associations (step 28d): the handler loads them, the method takes them.
pub fn list_links(
    view: &View<'_>,
    c: &ClassView<'_>,
    q: &Query,
) -> Result<Vec<crate::domain::Link>, CartridgeError> {
    let Some(cond) = q.condition.as_ref().filter(|_| q.list.is_some()) else {
        return Ok(Vec::new());
    };
    let links = crate::domain::links_of(view, c, &[cond], &q.params, &q.id)?;
    let element = rust::ident(&rust::snake(q.element.as_deref().unwrap_or_default()));
    if let Some(l) = links.iter().find(|l| l.var == element) {
        return Err(unsupported(
            &q.id,
            format!(
                "the {} has the name of the element of the query",
                crate::domain::tuml_words(&l.var.replace('_', " "))
            ),
        ));
    }
    Ok(links)
}

fn list_method(view: &View<'_>, c: &ClassView<'_>, q: &Query) -> Result<String, CartridgeError> {
    let list = q.list.as_deref().expect("a query of a list");
    let f = c
        .fields
        .iter()
        .find(|f| f.attr.is_some_and(|a| a.id == list))
        .ok_or_else(|| unsupported(&q.id, format!("{list} is not stored")))?;
    let a = f.attr.expect("found by its attribute");
    let (item, ty) = prim_type(view.model, &a.r#type)
        .ok_or_else(|| unsupported(&q.id, "a list of objects is not a value"))?;
    if ty == Ty::Text {
        return Err(unsupported(
            &q.id,
            "the elements of a list of texts are not copied: query a list of values",
        ));
    }
    let element = q.element.clone().unwrap_or_default();
    let mut text = q
        .description
        .clone()
        .unwrap_or_else(|| format!("The query `{}`.", q.name));
    text.push_str(&format!("\n\nModel element `{}`.", q.id));
    let mut s = String::from("\n");
    s.push_str(&doc::rust(&text, "    "));
    let mut params = vec!["&self".to_string()];
    if !q.params.is_empty() {
        params.push(format!("params: &{}", params_name(c, q)));
    }
    let links = list_links(view, c, q)?;
    params.extend(links.iter().map(|l| l.param()));
    let checked = checked(q);
    let ret = if checked {
        format!(" -> Result<{list}, Refusal>", list = rust::list_of(&item))
    } else {
        format!(" -> {list}", list = rust::list_of(&item))
    };
    s.push_str(&layout::signature(
        4,
        &format!("pub fn {}", method(q)),
        &params,
        &ret,
    ));
    if checked {
        s.push_str("        params.check()?;\n");
    }
    let f_ident = f.ident.clone();
    let mut chain = vec![format!("self.{}", f.ident), "iter()".to_string()];
    let mut filter = None;
    if let Some(cond) = &q.condition {
        let class = ClassScope {
            links: &links,
            view,
            class: c,
            params: &[],
        };
        let scope = ListScope {
            class: &class,
            element: &element,
            element_ty: ty.clone(),
            params: &q.params,
            model: view.model,
        };
        let (doc, _) = rust::expr_doc(&q.id, cond, &scope)?;
        let params = format!("|&&{}|", rust::ident(&rust::snake(&element)));
        chain.push(format!("filter({params} {})", doc.flat()));
        filter = Some(Doc::closure(params, doc));
    }
    if q.condition.is_some() {
        chain.push("copied()".to_string());
        chain.push("collect()".to_string());
    } else {
        // Every element: the list itself.
        chain = vec![format!("self.{}", f.ident), "clone()".to_string()];
    }
    // A condition too long for one line: laid out as rustfmt does.
    let long = filter
        // `            .filter(…)`: past 100 columns at indent 12.
        .filter(|_| chain.iter().any(|c| 12 + 1 + c.len() > WIDTH))
        .map(|f| {
            Doc::atom(format!("self.{}", f_ident))
                .method("iter", vec![])
                .method("filter", vec![f])
                .method("copied", vec![])
                .method("collect", vec![])
        });
    match &q.ordering {
        // `ordered by the reading` (step 27): the values sorted; equal
        // values are the same, so the order is fixed either way.
        Some(o) => {
            let head = format!("let mut answers: {list} =", list = rust::list_of(&item));
            s.push_str(&match &long {
                Some(d) => rust_layout::statement(8, &head, d, ";"),
                None => let_chain(&format!("{head} "), &chain),
            });
            s.push_str("        answers.sort_unstable();\n");
            if o.descending {
                s.push_str("        answers.reverse();\n");
            }
            s.push_str(if checked {
                "        Ok(answers)\n"
            } else {
                "        answers\n"
            });
        }
        None => match long {
            Some(d) => {
                let d = if checked { Doc::call("Ok", vec![d]) } else { d };
                s.push_str(&format!("        {}\n", rust_layout::expression(8, &d)));
            }
            None => s.push_str(&chain_text(&chain, checked)),
        },
    }
    s.push_str("    }\n");
    Ok(s)
}

/// `let … = CHAIN;` as rustfmt lays it out at indent 8: on one line when
/// the chain fits 60 characters and the line 100, otherwise the root on the
/// first line and one call per line.
fn let_chain(head: &str, chain: &[String]) -> String {
    let one = chain.join(".");
    let line = format!("        {head}{one};\n");
    if one.len() <= CALL && line.len() <= WIDTH + 1 {
        return line;
    }
    let (root, field) = chain[0].split_once('.').expect("self.field");
    let mut s = format!("        {head}{root}\n            .{field}\n");
    let last = chain.len() - 1;
    for (i, link) in chain[1..].iter().enumerate() {
        let end = if i + 1 == last { ";" } else { "" };
        s.push_str(&format!("            .{link}{end}\n"));
    }
    s
}

/// A method chain as rustfmt lays it out in a body at indent 8: on one line
/// up to 60 characters, otherwise one call per line; inside `Ok(…)` the
/// root breaks from its field.
fn chain_text(chain: &[String], wrapped: bool) -> String {
    let one = chain.join(".");
    let mut s = String::new();
    if one.len() <= CALL {
        if wrapped {
            s.push_str(&format!("        Ok({one})\n"));
        } else {
            s.push_str(&format!("        {one}\n"));
        }
        return s;
    }
    if wrapped {
        let (root, field) = chain[0].split_once('.').expect("self.field");
        s.push_str(&format!("        Ok({root}\n            .{field}\n"));
    } else {
        s.push_str(&format!("        {}\n", chain[0]));
    }
    let last = chain.len() - 1;
    for (i, link) in chain[1..].iter().enumerate() {
        let end = if wrapped && i + 1 == last { ")" } else { "" };
        s.push_str(&format!("            .{link}{end}\n"));
    }
    s
}

/// Names of a finder's condition in SQL.
struct FinderScope<'v, 'a> {
    view: &'v View<'a>,
    class: &'v ClassView<'a>,
    params: &'v [Parameter],
    /// The placeholders before the parameters': `$1` is the object a query
    /// that follows an association starts from.
    offset: usize,
}

impl SqlScope for FinderScope<'_, '_> {
    fn column(&self, attr: &str) -> Option<String> {
        let f = self
            .class
            .fields
            .iter()
            .find(|f| f.attr.is_some_and(|a| a.id == attr))?;
        if f.column.nullable || f.column.max_elements.is_some() {
            return None;
        }
        Some(quote(&f.column.name))
    }
    fn param(&self, name: &str) -> Option<usize> {
        self.params
            .iter()
            .position(|p| p.name == name)
            .map(|i| i + 1 + self.offset)
    }
    fn end(&self, end: &str) -> Option<String> {
        let f = self
            .class
            .fields
            .iter()
            .find(|f| f.column.source.as_deref() == Some(end))?;
        Some(format!(
            "{}.{}",
            quote(&self.class.table.name),
            quote(&f.column.name)
        ))
    }
    fn literal(&self, id: &str) -> Option<String> {
        self.view
            .model
            .enums
            .iter()
            .flat_map(|e| e.literals.iter())
            .find(|l| l.id == id)
            .map(|l| l.name.clone())
    }
    /// `(SELECT "blocked" FROM "customer" WHERE "id" = "order"."customer_id")`,
    /// nested once per association followed.
    fn linked(&self, object: &qed_model::ir::Expr, attr: &str) -> Result<String, String> {
        let member = qed_model::ir::Expr::Member {
            object: Box::new(object.clone()),
            attr: attr.to_string(),
        };
        let links = crate::domain::links_of(self.view, self.class, &[&member], &[], "")
            .map_err(|e| e.to_string())?;
        let table = |var: &str| {
            self.view
                .classes
                .iter()
                .find(|v| v.var == var)
                .expect("a link reaches a stored class")
        };
        // From the selected table outwards: each key is read from the
        // object before it.
        let mut key = String::new();
        for (i, l) in links.iter().enumerate() {
            let near = match &l.from {
                None => self.class,
                Some(v) => table(&links.iter().find(|m| &m.var == v).expect("prefix").store),
            };
            key = if i == 0 {
                format!("{}.{}", quote(&near.table.name), quote(&l.column))
            } else {
                format!(
                    "(SELECT {} FROM {} WHERE \"id\" = {key})",
                    quote(&l.column),
                    quote(&near.table.name)
                )
            };
        }
        let last = links.last().ok_or("no object is followed")?;
        let target = table(&last.store);
        let f = target
            .fields
            .iter()
            .find(|f| f.attr.is_some_and(|a| a.id == attr))
            .filter(|f| !f.column.nullable && f.column.max_elements.is_none())
            .ok_or_else(|| format!("{attr} is not a stored single value"))?;
        Ok(format!(
            "(SELECT {} FROM {} WHERE \"id\" = {key})",
            quote(&f.column.name),
            quote(&target.table.name)
        ))
    }
}

/// The SQL and the store function of each finder of a class (`store.rs`).
pub fn store_part(view: &View<'_>, c: &ClassView<'_>) -> Result<String, CartridgeError> {
    let mut s = String::new();
    for q in of(view, c).into_iter().filter(|q| q.selects.is_some()) {
        let cols: Vec<String> = c.fields.iter().map(|f| quote(&f.column.name)).collect();
        let table = quote(&c.table.name);
        let mut sql = match &q.projection {
            None => format!("SELECT {} FROM {table}", cols.join(", ")),
            Some(p) => {
                let f = c
                    .fields
                    .iter()
                    .find(|f| f.attr.is_some_and(|a| &a.id == p))
                    .ok_or_else(|| unsupported(&q.id, format!("{p} is not stored")))?;
                let distinct = if q.distinct { "DISTINCT " } else { "" };
                format!("SELECT {distinct}{} FROM {table}", quote(&f.column.name))
            }
        };
        let offset = usize::from(q.follows.is_some());
        let mut wheres = Vec::new();
        if q.follows.is_some() {
            let (with, w) = reached(view, q)?;
            sql = format!("{with} {sql}");
            wheres.push(w);
        }
        if let Some(cond) = &q.condition {
            let scope = FinderScope {
                view,
                class: c,
                params: &q.params,
                offset,
            };
            let w = qed_cartridge_sql_postgres::condition(cond, &scope)
                .map_err(|reason| unsupported(&q.id, reason))?;
            wheres.push(if wheres.is_empty() {
                w
            } else {
                format!("({w})")
            });
        }
        if !wheres.is_empty() {
            sql.push_str(&format!(" WHERE {}", wheres.join(" AND ")));
        }
        // A finder answers in a fixed order: by id, or by the value when
        // each value is given once; `ordered by the KEY` (step 27) first by
        // the key, texts by their bytes as on every target, then by id.
        match (&q.ordering, &q.projection, q.distinct) {
            (Some(o), _, distinct) => {
                let key = o.key.as_deref().expect("a finder orders by an attribute");
                let f = c
                    .fields
                    .iter()
                    .find(|f| f.attr.is_some_and(|a| a.id == key))
                    .ok_or_else(|| unsupported(&q.id, format!("{key} is not stored")))?;
                let text = f.attr.is_some_and(|a| {
                    a.r#type
                        == qed_model::ir::TypeRef::PrimTypeRef {
                            prim: qed_model::ir::PrimType::String,
                        }
                });
                let collate = if text { " COLLATE \"C\"" } else { "" };
                let dir = if o.descending { " DESC" } else { "" };
                if distinct {
                    // `SELECT DISTINCT` orders only by what it selects.
                    let column = quote(&f.column.name);
                    sql = sql.replacen(
                        &format!("DISTINCT {column}"),
                        &format!("DISTINCT {column}{collate}"),
                        1,
                    );
                    sql.push_str(&format!(" ORDER BY 1{dir}"));
                } else {
                    sql.push_str(&format!(
                        " ORDER BY {}{collate}{dir}, \"id\"",
                        quote(&f.column.name)
                    ));
                }
            }
            (None, Some(_), true) => sql.push_str(" ORDER BY 1"),
            _ => sql.push_str(" ORDER BY \"id\""),
        }
        let name = function(c, q);
        let konst = name.to_ascii_uppercase();
        s.push('\n');
        s.push_str(&layout::const_str(&konst, &rust::raw(&sql)));
        let item = item_type(view, c, q)?;
        let mut text = q
            .description
            .clone()
            .unwrap_or_else(|| format!("The query `{}`.", q.name));
        text.push_str(&format!("\n\nModel element `{}`.", q.id));
        s.push('\n');
        s.push_str(&doc::rust(&text, ""));
        let mut params = vec!["db: &(impl GenericClient + Sync)".to_string()];
        if q.follows.is_some() {
            params.push("id: Uuid".to_string());
        }
        if !q.params.is_empty() {
            params.push(format!("params: &{}", params_name(c, q)));
        }
        s.push_str(&layout::signature(
            0,
            &format!("pub async fn {name}"),
            &params,
            &format!(" -> Result<{list}, ApiError>", list = rust::list_of(&item)),
        ));
        let mut args: Vec<String> = Vec::new();
        if q.follows.is_some() {
            args.push("&id".to_string());
        }
        args.extend(
            q.params
                .iter()
                .map(|p| format!("&params.{}", param_ident(p))),
        );
        let args = layout::list(0, "&[", &args, "]", layout::ARRAY);
        let call = format!("    let rows = db.query({konst}, {args}).await?;");
        // rustfmt keeps a chain on one line up to 60 characters.
        let chain = format!("db.query({konst}, {args}).await?");
        let inner = format!("{konst}, {args}");
        if call.len() <= WIDTH && !call.contains('\n') && chain.len() <= CALL {
            s.push_str(&call);
            s.push('\n');
        } else if !inner.contains('\n') && inner.len() <= CALL {
            s.push_str(&format!(
                "    let rows = db\n        .query({inner})\n        .await?;\n"
            ));
        } else {
            return Err(unsupported(
                &q.id,
                "too many parameters for the generated layout",
            ));
        }
        if q.projection.is_some() {
            s.push_str(
                "    Ok(rows\n        .iter()\n        .map(|row| row.try_get(0))\n        .collect::<Result<_, _>>()?)\n}\n",
            );
        } else {
            s.push_str(&format!(
                "    Ok(rows.iter().map({}_from).collect::<Result<_, _>>()?)\n}}\n",
                c.var
            ));
        }
    }
    Ok(s)
}

/// The objects a query reaches by following an association end again and
/// again from the object `$1`: a recursive common table expression over the
/// table that stores the links, and the condition that keeps the objects it
/// holds. `UNION` takes each object once, so the search ends even when the
/// links go round in a circle.
fn reached(view: &View<'_>, q: &Query) -> Result<(String, String), CartridgeError> {
    let end = q.follows.as_deref().expect("a query that follows an end");
    let assoc = view
        .model
        .associations
        .iter()
        .find(|a| a.ends.iter().any(|e| e.id == end))
        .ok_or_else(|| unsupported(&q.id, format!("{end} is not an association end")))?;
    let [a, b] = assoc.ends.as_slice() else {
        return Err(unsupported(
            &q.id,
            "only an association of two ends is followed",
        ));
    };
    let other = if a.id == end { &b.id } else { &a.id };
    let source = |t: &qed_model::psm::Table, id: &str| {
        t.columns
            .iter()
            .find(|c| c.source.as_deref() == Some(id))
            .map(|c| quote(&c.name))
    };
    let link = view
        .platform
        .database
        .tables
        .iter()
        .find_map(|t| {
            let (from, to) = match (source(t, other), source(t, end)) {
                (Some(from), Some(to)) => (from, to),
                (Some(from), None) => (from, quote("id")),
                (None, Some(to)) => (quote("id"), to),
                (None, None) => return None,
            };
            Some((quote(&t.name), from, to))
        })
        .ok_or_else(|| unsupported(&q.id, format!("no table stores the links of {end}")))?;
    let (table, from, to) = link;
    let with = format!(
        "WITH RECURSIVE \"reached\" (\"id\") AS (SELECT {to} FROM {table} WHERE {from} = $1 AND {to} IS NOT NULL UNION SELECT s.{to} FROM {table} s JOIN \"reached\" r ON s.{from} = r.\"id\" WHERE s.{to} IS NOT NULL)"
    );
    Ok((
        with,
        "\"id\" IN (SELECT \"id\" FROM \"reached\")".to_string(),
    ))
}

/// The handler of a query's operation (`api.rs`).
pub fn handler(
    view: &View<'_>,
    c: &ClassView<'_>,
    q: &Query,
    head: &str,
    state: String,
    path: String,
) -> Result<String, CartridgeError> {
    let item = item_type(view, c, q)?;
    let mut params = vec![state];
    if q.list.is_some() || q.follows.is_some() {
        params.push(path);
    }
    if !q.params.is_empty() {
        // As the platform model says: in the body when one is about a person.
        let from = if in_body(q) { "Json" } else { "Query" };
        params.push(format!("{from}(params): {from}<{}>", params_name(c, q)));
    }
    let mut s = layout::signature(
        0,
        head,
        &params,
        &format!(
            " -> Result<Json<{list}>, ApiError>",
            list = rust::list_of(&item)
        ),
    );
    let by_ref = if q.params.is_empty() { "" } else { "&params" };
    let links = list_links(view, c, q)?;
    if q.list.is_some() && !links.is_empty() {
        // The objects the condition reads, loaded from the object (step
        // 28d), then passed to the method.
        s.push_str(&format!(
            "    let db = app.pool.get().await?;\n    let item = store::{}_get(&**db, id, false).await?;\n",
            c.var
        ));
        let mut args = Vec::new();
        if !q.params.is_empty() {
            args.push("&params".to_string());
        }
        let mut optional: Vec<String> = Vec::new();
        for l in &links {
            let from = l.from.as_deref().unwrap_or("item");
            let from_optional = optional.iter().any(|v| v == from);
            for line in l.load_in("&**db", from, from_optional, false).lines() {
                s.push_str(&format!("    {line}\n"));
            }
            if l.loads_optional(from_optional) {
                optional.push(l.var.clone());
            }
            args.push(l.arg_of(&l.var, &optional));
        }
        let close = if checked(q) { ")?;" } else { ");" };
        let call = layout::list(
            4,
            &format!("let answers = item.{}(", method(q)),
            &args,
            close,
            CALL,
        );
        if call.lines().any(|l| l.len() + 4 > WIDTH) {
            return Err(unsupported(
                &q.id,
                "the query's name is too long for the generated layout",
            ));
        }
        s.push_str(&format!("    {call}\n    Ok(Json(answers))\n}}\n"));
    } else if q.list.is_some() {
        let call = format!("item.{}({by_ref})", method(q));
        let call = if checked(q) { format!("{call}?") } else { call };
        s.push_str(&format!(
            "    let db = app.pool.get().await?;\n    let item = store::{}_get(&**db, id, false).await?;\n    Ok(Json({call}))\n}}\n",
            c.var
        ));
    } else {
        if checked(q) {
            s.push_str("    params.check()?;\n");
        }
        let mut args = vec!["&**db"];
        if q.follows.is_some() {
            args.push("id");
        }
        if !q.params.is_empty() {
            args.push("&params");
        }
        s.push_str("    let db = app.pool.get().await?;\n");
        if q.follows.is_some() {
            // An object that does not exist is not found, rather than
            // reaching nothing.
            s.push_str(&format!(
                "    store::{}_get(&**db, id, false).await?;\n",
                c.var
            ));
        }
        // rustfmt keeps the arguments of `Ok(…)`, `Json(…)` and the call, on
        // one line up to 60 characters; beyond, the call goes on a line of
        // its own.
        let chain = format!("store::{}({}).await?", function(c, q), args.join(", "));
        let call = if "Json()".len() + chain.len() <= CALL {
            format!("    Ok(Json({chain}))")
        } else {
            format!("    Ok(Json(\n        {chain},\n    ))")
        };
        if call.lines().any(|l| l.len() > WIDTH) {
            return Err(unsupported(
                &q.id,
                "the query's name is too long for the generated layout",
            ));
        }
        s.push_str(&call);
        s.push_str("\n}\n");
    }
    Ok(s)
}
