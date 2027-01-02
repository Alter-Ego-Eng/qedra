//! The storage module of the service (`src/store.rs`), made by the
//! transformation `model/transformations/rust-store.tuml` and printed by
//! `model/grammar/rust.print.ebnf` (step 56c). Its imports, the lookups of
//! objects by a reference and the queries are still written here, and take
//! the places the transformation leaves them.

use std::sync::LazyLock;

use qed_cartridge_api::{CartridgeError, rust, targets};
use qed_cartridge_sql_postgres::quote;
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
use qed_model::metamodels;
use qed_model::transformation::Transformation;
use serde_json::{Value, json};

use crate::domain::{ClassView, View};
use crate::layout;

static STORE: LazyLock<Transformation> = LazyLock::new(|| {
    qed_transform::shipped(include_str!(
        "../../../../model/transformations/rust-store.tuml"
    ))
    .unwrap_or_else(|e| panic!("model/transformations/rust-store.tuml: {e}"))
});

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "rust.print",
        include_str!("../../../../model/grammar/rust.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/rust.print.ebnf: {e}"))
});

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("rust-axum: {e}"))
}

fn constant(name: &str, sql: &str) -> String {
    layout::const_str(name, &rust::raw(sql))
}

/// The objects whose rules read another object, by its key (step 28d): the
/// handlers of that object check their rules again when it changes. Locked
/// as the object itself is, so that the check and the change do not race.
fn by_link(c: &ClassView<'_>, keys: &[(String, String)]) -> String {
    let mut s = String::new();
    let cols: Vec<String> = c.fields.iter().map(|f| quote(&f.column.name)).collect();
    let up = c.var.to_ascii_uppercase();
    let (name, var) = (&c.name, &c.var);
    for (key, column) in keys {
        let konst = format!("{up}_BY_{}", key.to_ascii_uppercase());
        s.push('\n');
        s.push_str(&constant(
            &konst,
            &format!(
                "SELECT {} FROM {} WHERE {} = $1 ORDER BY \"id\"",
                cols.join(", "),
                quote(&c.table.name),
                quote(column)
            ),
        ));
        s.push_str(&format!(
            "\n/// Every {} whose {} is the one given, by id.\n",
            c.class.name,
            key.trim_end_matches("_id").replace('_', " ")
        ));
        s.push_str(&layout::signature(
            0,
            &format!("pub async fn {var}_by_{key}"),
            &[
                "db: &(impl GenericClient + Sync)".into(),
                "key: Uuid".into(),
            ],
            &format!(" -> Result<{list}, ApiError>", list = rust::list_of(name)),
        ));
        s.push_str(&format!(
            "    let rows = db.query({konst}, &[&key]).await?;\n    Ok(rows.iter().map({var}_from).collect::<Result<_, _>>()?)\n}}\n"
        ));
    }
    s
}

/// The foreign keys of the class's table that handlers look its objects up
/// by (step 28d): to check again the rules of those that read another
/// object, and to load the objects of an end holding a list.
fn lookups(view: &View<'_>, c: &ClassView<'_>) -> Result<Vec<(String, String)>, CartridgeError> {
    let mut keys: Vec<(String, String)> = Vec::new();
    let mut add = |l: &crate::domain::Link| {
        let k = (l.key.clone(), l.column.clone());
        if !keys.contains(&k) {
            keys.push(k);
        }
    };
    // The key a rule's link follows is held by the object it starts from:
    // the object of the rule, or the one before it on the path.
    for d in &view.classes {
        let links = crate::domain::rule_links(view, d)?;
        for l in links.iter().filter(|l| !l.list) {
            let holder = match &l.from {
                Some(f) => links
                    .iter()
                    .find(|m| &m.var == f)
                    .map_or("", |m| m.store.as_str()),
                None => d.var.as_str(),
            };
            if holder == c.var {
                add(l);
            }
        }
    }
    for d in &view.classes {
        let mut links = crate::domain::rule_links(view, d)?;
        for e in &d.events {
            links.extend(crate::domain::event_links(view, d, e)?);
        }
        for q in crate::query::of(view, d) {
            links.extend(crate::query::list_links(view, d, q)?);
        }
        for l in links.iter().filter(|l| l.list && l.store == c.var) {
            add(l);
        }
    }
    Ok(keys)
}

/// The names the module imports: what its tables store, and what the
/// queries still written here take.
fn imports(view: &View<'_>) -> String {
    let stored = view.enums.iter().filter(|e| e.stored);
    let stored: Vec<String> = stored.map(|e| e.name.clone()).collect();
    let json: Vec<String> = crate::nested::roots(view)
        .iter()
        .map(|t| crate::nested::type_name(view.model, t))
        .collect();
    let mut s = String::new();
    if stored.is_empty() && json.is_empty() {
        s.push_str("use tokio_postgres::types::ToSql;\n");
    } else {
        let json = if json.is_empty() { "" } else { "Json, " };
        s.push_str(&format!(
            "use bytes::BytesMut;\nuse tokio_postgres::types::{{FromSql, IsNull, {json}ToSql, Type, to_sql_checked}};\n"
        ));
    }
    s.push_str("use tokio_postgres::{GenericClient, Row};\nuse uuid::Uuid;\n\n");
    s.push_str("use crate::error::ApiError;\n");
    let mut names: Vec<String> = view.classes.iter().map(|c| c.name.clone()).collect();
    names.extend(stored);
    names.extend(json);
    for c in &view.classes {
        for q in crate::query::of(view, c) {
            if q.selects.is_some() && crate::query::asked(q) {
                names.push(crate::query::params_name(c, q));
            }
        }
    }
    names.sort_unstable();
    if !names.is_empty() {
        s.push_str(&layout::use_list("crate::model::", &names));
        s.push('\n');
    }
    s.push_str("use crate::page;");
    s
}

/// `src/store.rs`.
pub fn store_rs(view: &View<'_>) -> Result<String, CartridgeError> {
    let mut file = qed_transform::run(
        &STORE,
        &[metamodels::qed(), metamodels::psm(), metamodels::target()],
        metamodels::rust(),
        &[
            serde_json::to_value(view.model).map_err(fail)?,
            serde_json::to_value(view.platform).map_err(fail)?,
            serde_json::to_value(targets::rust()).map_err(fail)?,
        ],
    )
    .map_err(CartridgeError::Transformation)?;
    let items = file["items"]
        .as_array_mut()
        .ok_or_else(|| fail("no items"))?;
    for item in items.iter_mut() {
        let Some(place) = item["Written"]["text"].as_str() else {
            continue;
        };
        let text = match view.classes.iter().find(|c| c.var == place) {
            Some(c) => by_link(c, &lookups(view, c)?) + &crate::query::store_part(view, c)?,
            None => imports(view),
        };
        // An empty line already stands between two items.
        let text = text
            .strip_prefix('\n')
            .unwrap_or(&text)
            .trim_end_matches('\n');
        *item = json!({ "Written": { "text": text } });
    }
    items.retain(|i: &Value| i["Written"]["text"] != "");
    qed_model::grammar::unparse::print(&GRAMMAR, "source_file", &file).map_err(fail)
}
