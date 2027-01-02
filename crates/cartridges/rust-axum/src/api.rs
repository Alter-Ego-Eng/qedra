//! The HTTP module of the service (`src/api.rs`): one route and one handler
//! per operation of the platform model, with its span name.

use qed_cartridge_api::{CartridgeError, rust};
use qed_model::ir::Query;
use qed_model::psm::{HttpMethod, Operation, OperationKind};

use crate::domain::{ClassView, View, header_for, unsupported};
use crate::layout::{self, WIDTH};

/// Types of the generated service that a class must not be named after.
const SERVICE_NAMES: [&str; 7] = [
    "ApiError",
    "App",
    "Auth",
    "Json",
    "Router",
    "StatusCode",
    "Uuid",
];

fn method(m: &HttpMethod) -> &'static str {
    match m {
        HttpMethod::Get => "get",
        HttpMethod::Post => "post",
        HttpMethod::Patch => "patch",
        HttpMethod::Delete => "delete",
    }
}

fn handler_name(view: &View<'_>, op: &Operation) -> Result<String, CartridgeError> {
    if op.kind == OperationKind::Health {
        return Ok("health".into());
    }
    let c = class_of(view, op)?;
    Ok(match op.kind {
        // `_on_`: an event may be called `read` or `create`, as the handlers
        // below are.
        OperationKind::Event => format!(
            "{}_on_{}",
            c.var,
            rust::snake(op.event.as_deref().unwrap_or_default())
        ),
        OperationKind::List => format!("{}_list", c.var),
        OperationKind::Create => format!("{}_create", c.var),
        OperationKind::Read => format!("{}_read", c.var),
        OperationKind::Update => format!("{}_update", c.var),
        OperationKind::Delete => format!("{}_delete", c.var),
        OperationKind::Query => {
            let q = query_of(view, op)?;
            crate::query::function(c, q)
        }
        OperationKind::Check => secret_of(c, op)?.handler(),
        OperationKind::Health => unreachable!(),
    })
}

fn class_of<'v, 'a>(
    view: &'v View<'a>,
    op: &Operation,
) -> Result<&'v ClassView<'a>, CartridgeError> {
    let resource = op.resource.as_deref().unwrap_or_default();
    view.classes
        .iter()
        .find(|c| c.table.name == resource)
        .ok_or_else(|| {
            unsupported(
                &op.id,
                format!("no class is stored in the table {resource}"),
            )
        })
}

/// The secret a check is about: its source.
fn secret_of<'c, 'a>(
    c: &'c ClassView<'a>,
    op: &Operation,
) -> Result<&'c crate::secrets::SecretView<'a>, CartridgeError> {
    let id = op.source.as_deref().unwrap_or_default();
    c.secrets
        .iter()
        .find(|x| x.kept.source == id)
        .ok_or_else(|| unsupported(&op.id, format!("no secret {id}")))
}

/// The query a query operation answers: its source.
fn query_of<'v>(view: &'v View<'_>, op: &Operation) -> Result<&'v Query, CartridgeError> {
    let id = op.source.as_deref().unwrap_or_default();
    view.model
        .queries
        .iter()
        .find(|q| q.id == id)
        .ok_or_else(|| unsupported(&op.id, format!("no query {id}")))
}

fn instrument(op: &Operation) -> String {
    let name = rust::string(&op.span);
    let args = format!("name = {name}, skip_all");
    let one = format!("#[tracing::instrument({args})]\n");
    // rustfmt's `attr_fn_like_width`: 70 characters of arguments.
    if one.len() <= WIDTH + 1 && args.len() <= 70 {
        one
    } else {
        // rustfmt puts the arguments of a long attribute one per line,
        // without a trailing comma.
        format!("#[tracing::instrument(\n    name = {name},\n    skip_all\n)]\n")
    }
}

fn handler(view: &View<'_>, op: &Operation) -> Result<String, CartridgeError> {
    let name = handler_name(view, op)?;
    let mut s = format!("\n/// `{}`: operation `{}`.\n", op.span, op.id);
    s.push_str(&instrument(op));
    if op.kind == OperationKind::Health {
        s.push_str(
            "async fn health() -> Json<serde_json::Value> {\n    Json(serde_json::json!({ \"status\": \"ok\" }))\n}\n",
        );
        return Ok(s);
    }
    let c = class_of(view, op)?;
    let ty = &c.name;
    let var = &c.var;
    let state = "State(app): State<App>".to_string();
    let path = "Path(id): Path<Uuid>".to_string();
    let head = format!("async fn {name}");
    match op.kind {
        OperationKind::List => {
            s.push_str(&layout::signature(
                0,
                &head,
                &[state, "Query(from): Query<page::After>".into()],
                &format!(" -> Result<Json<page::Page<{ty}>>, ApiError>"),
            ));
            s.push_str(&format!(
                "    let db = app.pool.get().await?;\n    Ok(Json(store::{var}_list(&**db, from.after).await?))\n}}\n"
            ));
        }
        OperationKind::Create => {
            s.push_str(&layout::signature(
                0,
                &head,
                &[state, format!("Json(new): Json<{}>", c.new_name())],
                &format!(" -> Result<(StatusCode, Json<{ty}>), ApiError>"),
            ));
            // The owners first: the object's own rules may lock one of them.
            let own = collected(format!(
                "{}{}",
                owner_checks(view, c, false)?.1,
                own_checks(view, c, &[])?
            ));
            let (take, hash, put) = secret_steps(c, "new");
            if own.is_empty() && put.is_empty() {
                s.push_str(&format!(
                    "    let item = {ty}::new(Uuid::new_v4(), new);\n    ensure(item.violations())?;\n    let db = app.pool.get().await?;\n    store::{var}_insert(&**db, &item).await?;\n    Ok((StatusCode::CREATED, Json(item)))\n}}\n"
                ));
            } else {
                // Stored first, so that a missing object is the reference
                // error of the database; then the rules that read it.
                s.push_str(&format!(
                    "{take}    let item = {ty}::new(Uuid::new_v4(), new);\n    ensure(item.violations())?;\n{hash}    let mut db = app.pool.get().await?;\n    let tx = db.transaction().await?;\n    store::{var}_insert(&*tx, &item).await?;\n{put}{own}    tx.commit().await?;\n    Ok((StatusCode::CREATED, Json(item)))\n}}\n"
                ));
            }
        }
        OperationKind::Read => {
            s.push_str(&layout::signature(
                0,
                &head,
                &[state, path],
                &format!(" -> Result<Json<{ty}>, ApiError>"),
            ));
            s.push_str(&format!(
                "    let db = app.pool.get().await?;\n    Ok(Json(store::{var}_get(&**db, id, false).await?))\n}}\n"
            ));
        }
        OperationKind::Update => {
            s.push_str(&layout::signature(
                0,
                &head,
                &[
                    state,
                    path,
                    format!("Json(changes): Json<{}>", c.changes_name()),
                ],
                &format!(" -> Result<Json<{ty}>, ApiError>"),
            ));
            let (was, owners) = owner_checks(view, c, true)?;
            let checks = collected(format!(
                "{owners}{}{}",
                own_checks(view, c, &[])?,
                reverse_checks(view, c)?
            ));
            let (take, hash, put) = secret_steps(c, "changes");
            s.push_str(&format!(
                "{take}{hash}    let mut db = app.pool.get().await?;\n    let tx = db.transaction().await?;\n    let mut item = store::{var}_get(&*tx, id, true).await?;\n{was}    item.apply(changes);\n    ensure(item.violations())?;\n    store::{var}_update(&*tx, &item).await?;\n{put}{checks}    tx.commit().await?;\n    Ok(Json(item))\n}}\n"
            ));
        }
        OperationKind::Delete => {
            s.push_str(&layout::signature(
                0,
                &head,
                &[state, path],
                " -> Result<StatusCode, ApiError>",
            ));
            let owners = collected(owner_checks(view, c, false)?.1);
            if owners.is_empty() {
                s.push_str(&format!(
                    "    let db = app.pool.get().await?;\n    if store::{var}_delete(&**db, id).await? {{\n        Ok(StatusCode::NO_CONTENT)\n    }} else {{\n        Err(ApiError::NotFound)\n    }}\n}}\n"
                ));
            } else {
                // Its owner's rules may need it (`the number of the orders
                // is at least 1`): checked once it is gone.
                s.push_str(&format!(
                    "    let mut db = app.pool.get().await?;\n    let tx = db.transaction().await?;\n    let item = store::{var}_get(&*tx, id, true).await?;\n    store::{var}_delete(&*tx, id).await?;\n{owners}    tx.commit().await?;\n    Ok(StatusCode::NO_CONTENT)\n}}\n"
                ));
            }
        }
        OperationKind::Event => {
            let event = op.event.as_deref().unwrap_or_default();
            let e = c
                .events
                .iter()
                .find(|e| e.name == event)
                .ok_or_else(|| unsupported(&op.id, format!("{ty} has no event {event}")))?;
            let mut params = vec![state, path];
            let mut args = Vec::new();
            if !e.params.is_empty() {
                params.push(format!("Json(params): Json<{}>", c.params_name(e)));
                for p in e.params {
                    args.push(format!("params.{}", rust::ident(&rust::snake(&p.name))));
                }
            }
            s.push_str(&layout::signature(
                0,
                &head,
                &params,
                &format!(" -> Result<Json<{ty}>, ApiError>"),
            ));
            // Objects reached through associations, read in the same
            // transaction before the event (step 28d).
            // Those the rules read too are locked, as in `own_checks`.
            // An event changes only its own object, so the objects its rules
            // read are loaded with the event's, and all those of one class
            // are locked together.
            let rules = crate::domain::rule_links(view, c)?;
            let ruled: Vec<String> = rules.iter().map(|l| l.var.clone()).collect();
            let links = crate::domain::event_links(view, c, e)?;
            let mut refs: Vec<&crate::domain::Link> = links.iter().collect();
            for l in &rules {
                if !refs.iter().any(|m| m.var == l.var) {
                    refs.push(l);
                }
            }
            let loads = crate::domain::loads(
                &refs,
                |l| l.from.clone().unwrap_or_else(|| "item".into()),
                |l| ruled.contains(&l.var),
                4,
                &mut Vec::new(),
            );
            let loaded: Vec<String> = refs.iter().map(|l| l.var.clone()).collect();
            for l in &links {
                args.push(l.arg());
            }
            let checks = collected(format!(
                "{}{}{}",
                owner_checks(view, c, false)?.1,
                own_checks(view, c, &loaded)?,
                reverse_checks(view, c)?
            ));
            let fire = format!("    item.{}({})?;", e.method, args.join(", "));
            if fire.len() > WIDTH {
                return Err(unsupported(
                    &op.id,
                    "too many parameters for the generated layout",
                ));
            }
            s.push_str(&format!(
                "    let mut db = app.pool.get().await?;\n    let tx = db.transaction().await?;\n    let mut item = store::{var}_get(&*tx, id, true).await?;\n{loads}{fire}\n    ensure(item.violations())?;\n    store::{var}_update(&*tx, &item).await?;\n{checks}    tx.commit().await?;\n    Ok(Json(item))\n}}\n"
            ));
        }
        OperationKind::Query => {
            let q = query_of(view, op)?;
            s.push_str(&crate::query::handler(view, c, q, &head, state, path)?);
        }
        OperationKind::Check => {
            s.push_str(&layout::signature(
                0,
                &head,
                &[state, path, "Json(guess): Json<secret::Guess>".into()],
                " -> Result<Json<secret::Checked>, ApiError>",
            ));
            s.push_str(&secret_of(c, op)?.answer());
        }
        OperationKind::Health => unreachable!(),
    }
    Ok(s)
}

/// What a handler that takes an object does with its secrets: takes them
/// from the request, hashes them, stores them.
fn secret_steps(c: &ClassView<'_>, from: &str) -> (String, String, String) {
    (
        c.secrets.iter().map(|x| x.take(from)).collect(),
        c.secrets.iter().map(|x| x.hashed(from)).collect(),
        c.secrets.iter().map(|x| x.put(from)).collect(),
    )
}

/// `src/api.rs`.
pub fn api_rs(view: &View<'_>, metrics_or_logs: bool) -> Result<String, CartridgeError> {
    let ops = &view.platform.api.operations;
    let mut s = header_for(view);
    s.push_str("//! The HTTP API: one route per operation of the platform model.\n\n");
    s.push_str("use std::sync::Arc;\n\n");
    let mut extract = vec!["DefaultBodyLimit", "State"];
    if ops.iter().any(|o| o.path.contains("{id}")) {
        extract.insert(1, "Path");
    }
    if ops.iter().any(|o| o.kind == OperationKind::List)
        || view.classes.iter().any(|c| {
            crate::query::of(view, c)
                .iter()
                .any(|q| crate::query::asked(q) && !crate::query::in_body(q))
        })
    {
        extract.insert(extract.len() - 1, "Query");
    }
    s.push_str(&format!("use axum::extract::{{{}}};\n", extract.join(", ")));
    if ops
        .iter()
        .any(|o| matches!(o.kind, OperationKind::Create | OperationKind::Delete))
    {
        s.push_str("use axum::http::StatusCode;\n");
    }
    let mut methods: Vec<&str> = ops.iter().map(|o| method(&o.method)).collect();
    methods.sort_unstable();
    methods.dedup();
    let methods: Vec<String> = methods.into_iter().map(String::from).collect();
    s.push_str(&layout::use_list("axum::routing::", &methods));
    s.push('\n');
    // Names the service takes for itself; deadpool's `Pool` is written in
    // full, so a class may be called Pool.
    for c in &view.classes {
        if SERVICE_NAMES.contains(&c.name.as_str()) {
            return Err(unsupported(
                &c.name,
                format!(
                    "the class {} has the name of a type of the generated service ({}): rename the class",
                    c.name,
                    SERVICE_NAMES.join(", ")
                ),
            ));
        }
    }
    s.push_str("use axum::{Json, Router, middleware};\n");
    if ops.iter().any(|o| o.kind != OperationKind::Health) {
        s.push_str("use uuid::Uuid;\n");
    }
    s.push_str("\nuse crate::auth::{self, Auth};\nuse crate::error::ApiError;\n");
    let mut names = vec!["Violation".to_string()];
    for c in &view.classes {
        names.push(c.name.clone());
        names.push(c.new_name());
        names.push(c.changes_name());
        for e in &c.events {
            if !e.params.is_empty() {
                names.push(c.params_name(e));
            }
        }
        for q in crate::query::of(view, c) {
            if crate::query::asked(q) {
                names.push(crate::query::params_name(c, q));
            }
            // An enumeration a query answers with.
            let item = crate::query::item_type(view, c, q)?;
            if view.enums.iter().any(|e| e.name == item) {
                names.push(item);
            }
        }
    }
    names.sort_unstable();
    names.dedup();
    if !names.is_empty() {
        s.push_str(&layout::use_list("crate::model::", &names));
        s.push('\n');
    }
    let secret = view.classes.iter().any(|c| !c.secrets.is_empty());
    s.push_str(if secret {
        "use crate::{limits, page, secret, store, telemetry};\n"
    } else {
        "use crate::{limits, page, store, telemetry};\n"
    });
    let _ = metrics_or_logs;

    s.push_str(
        r#"
/// What every handler shares.
#[derive(Clone)]
pub struct App {
    pub pool: deadpool_postgres::Pool,
    pub auth: Arc<Auth>,
}

impl App {
    pub fn new(pool: deadpool_postgres::Pool, auth: Auth) -> App {
        App {
            pool,
            auth: Arc::new(auth),
        }
    }
}

/// Refuse a change that breaks rules of the model.
fn ensure(violations: Vec<Violation>) -> Result<(), ApiError> {
    if violations.is_empty() {
        Ok(())
    } else {
        Err(ApiError::Rules(violations))
    }
}
"#,
    );
    // The router: authenticated operations behind the authentication layer.
    s.push_str("\npub fn router(app: App) -> Router {\n");
    let mut closed = String::new();
    let mut open = Vec::new();
    for op in ops {
        let line = format!(
            "        .route({}, {}({}))\n",
            rust::string(&op.path),
            method(&op.method),
            handler_name(view, op)?
        );
        if op.authenticated {
            // rustfmt breaks a call whose arguments pass 60 characters.
            let args = format!(
                "{}, {}({})",
                rust::string(&op.path),
                method(&op.method),
                handler_name(view, op)?
            );
            if line.len() > WIDTH + 1 || args.len() > layout::CALL {
                closed.push_str(&format!(
                    "        .route(\n            {},\n            {}({}),\n        )\n",
                    rust::string(&op.path),
                    method(&op.method),
                    handler_name(view, op)?
                ));
            } else {
                closed.push_str(&line);
            }
        } else {
            open.push(line);
        }
    }
    // A router with no operation of its own is a chain of one call, which
    // rustfmt keeps on its line.
    s.push_str(&if closed.is_empty() {
        "    let api = Router::new().route_layer(middleware::from_fn_with_state(\n        app.clone(),\n        auth::authenticate,\n    ));\n".to_string()
    } else {
        format!("    let api = Router::new()\n{closed}        .route_layer(middleware::from_fn_with_state(\n            app.clone(),\n            auth::authenticate,\n        ));\n")
    });
    s.push_str("    Router::new()\n");
    for line in open {
        s.push_str(&line);
    }
    s.push_str("        .merge(api)\n        .layer(DefaultBodyLimit::max(limits::BODY))\n        .layer(middleware::from_fn(limits::in_time))\n        .layer(middleware::from_fn(telemetry::observe))\n        .with_state(app)\n}\n");
    for op in ops {
        s.push_str(&handler(view, op)?);
    }
    Ok(s)
}

/// The checks of rules that read other objects, reporting every rule broken
/// at once: each check adds to `broken`, refused together at the end.
fn collected(checks: String) -> String {
    if checks.is_empty() {
        checks
    } else {
        format!("    let mut broken = Vec::new();\n{checks}    ensure(broken)?;\n")
    }
}

/// The rules of the object that read other objects (step 28d): those
/// objects, loaded and locked in the handler's transaction so that a change
/// to them waits for it, then the check. `loaded`: already loaded (by the
/// event, locked).
fn own_checks(
    view: &View<'_>,
    c: &ClassView<'_>,
    loaded: &[String],
) -> Result<String, CartridgeError> {
    let links = crate::domain::rule_links(view, c)?;
    if links.is_empty() {
        return Ok(String::new());
    }
    let pending: Vec<&crate::domain::Link> =
        links.iter().filter(|l| !loaded.contains(&l.var)).collect();
    let mut s = crate::domain::loads(
        &pending,
        |l| l.from.clone().unwrap_or_else(|| "item".into()),
        |_| true,
        4,
        &mut links
            .iter()
            .filter(|l| l.optional && loaded.contains(&l.var))
            .map(|l| l.var.clone())
            .collect(),
    );
    let args: Vec<String> = links.iter().map(|l| l.arg()).collect();
    s.push_str(&format!(
        "    broken.extend(item.linked_violations({}));\n",
        args.join(", ")
    ));
    Ok(s)
}

/// The rules of other objects that read this one (step 28d), checked again
/// after it changed: the objects are found by their foreign key, in the
/// transaction that holds this object locked. A rule that reads through
/// several associations (`the open of the country of the customer`) is
/// found by walking them back, one lookup per association; the objects it
/// reads beyond this one are locked, as their own handlers lock them.
fn reverse_checks(view: &View<'_>, c: &ClassView<'_>) -> Result<String, CartridgeError> {
    let mut s = String::new();
    for other in &view.classes {
        let links = crate::domain::rule_links(view, other)?;
        for l in links.iter().filter(|l| !l.list && l.store == c.var) {
            // From this object back to the one whose rule reads it.
            let mut chain = vec![l];
            while let Some(from) = &chain[chain.len() - 1].from {
                let prev = links
                    .iter()
                    .find(|m| &m.var == from)
                    .expect("the links of a path come first");
                chain.push(prev);
            }
            // The Rust name each object of the chain has in the checks.
            let mut bound: Vec<(String, String)> = vec![(l.var.clone(), "item".to_string())];
            let mut current = "item".to_string();
            for (k, link) in chain.iter().enumerate() {
                let (store, var) = match chain.get(k + 1) {
                    Some(holder) => (holder.store.clone(), holder.var.clone()),
                    None => (other.var.clone(), "other".to_string()),
                };
                s.push_str(&format!(
                    "{}for {var} in store::{store}_by_{}(&*tx, {current}.id).await? {{\n",
                    "    ".repeat(k + 1),
                    link.key
                ));
                bound.push((var.clone(), var.clone()));
                current = var;
            }
            let pad = "    ".repeat(chain.len() + 1);
            let name = |v: &str, bound: &[(String, String)]| {
                bound.iter().find(|(b, _)| b == v).map(|(_, n)| n.clone())
            };
            let unbound: Vec<&crate::domain::Link> = links
                .iter()
                .filter(|m| name(&m.var, &bound).is_none())
                .collect();
            let mut optional = Vec::new();
            s.push_str(&crate::domain::loads(
                &unbound,
                |m| match &m.from {
                    Some(f) => name(f, &bound).unwrap_or_else(|| f.clone()),
                    None => "other".to_string(),
                },
                |m| m.path.len() > l.path.len() && m.path.starts_with(&l.path) && !m.list,
                pad.len(),
                &mut optional,
            ));
            // An object found on the way back is there, even where the
            // rule's end may be empty: `Some(&item)`.
            let args: Vec<String> = links
                .iter()
                .map(|m| {
                    m.arg_of(
                        &name(&m.var, &bound).unwrap_or_else(|| m.var.clone()),
                        &optional,
                    )
                })
                .collect();
            s.push_str(&format!(
                "{pad}broken.extend(other.linked_violations({}));\n",
                args.join(", ")
            ));
            for k in (0..chain.len()).rev() {
                s.push_str(&format!("{}}}\n", "    ".repeat(k + 1)));
            }
        }
    }
    Ok(s)
}

/// The rules of the objects that hold this one in a list (step 28d), checked
/// again after it was written: its owner, locked, and the owner's list read
/// again in the transaction. `moved`: the object may have changed owner (an
/// update), so the owner before the change is checked too. Gives what goes
/// before the change and what goes after it.
fn owner_checks(
    view: &View<'_>,
    c: &ClassView<'_>,
    moved: bool,
) -> Result<(String, String), CartridgeError> {
    let (mut before, mut after) = (String::new(), String::new());
    for owner in &view.classes {
        let links = crate::domain::rule_links(view, owner)?;
        for l in links.iter().filter(|l| l.list && l.store == c.var) {
            let (head, key, pad) = if moved {
                let was = format!("was_{}", l.key);
                if !before.contains(&format!("let {was} ")) {
                    before.push_str(&format!("    let {was} = item.{};\n", l.key));
                }
                // Both owners, locked in the order of their ids so that two
                // moves in opposite directions do not wait on each other.
                // An object with no owner (its end may be empty) has none
                // to check.
                let each = if l.nullable {
                    "owners.into_iter().flatten()"
                } else {
                    "owners"
                };
                (
                    format!(
                        "    let mut owners = [{was}, item.{}];\n    owners.sort();\n    for key in {each} {{\n",
                        l.key
                    ),
                    "key".to_string(),
                    "        ",
                )
            } else if l.nullable {
                (
                    format!("    if let Some(key) = item.{} {{\n", l.key),
                    "key".to_string(),
                    "        ",
                )
            } else {
                ("    {\n".to_string(), format!("item.{}", l.key), "        ")
            };
            after.push_str(&head);
            after.push_str(&format!(
                "{pad}let owner = store::{}_get(&*tx, {key}, true).await?;\n",
                owner.var
            ));
            let all: Vec<&crate::domain::Link> = links.iter().collect();
            let mut optional = Vec::new();
            after.push_str(&crate::domain::loads(
                &all,
                |m| m.from.clone().unwrap_or_else(|| "owner".into()),
                |_| false,
                pad.len(),
                &mut optional,
            ));
            let args: Vec<String> = links.iter().map(|m| m.arg_of(&m.var, &optional)).collect();
            after.push_str(&format!(
                "{pad}broken.extend(owner.linked_violations({}));\n    }}\n",
                args.join(", ")
            ));
        }
    }
    Ok((before, after))
}
