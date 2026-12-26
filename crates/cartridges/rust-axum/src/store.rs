//! The storage module of the service (`src/store.rs`): SQL for each class
//! table of the platform model, and the text form of stored enumerations.

use qed_cartridge_api::{CartridgeError, rust};
use qed_cartridge_sql_postgres::quote;

use crate::domain::{ClassView, View, header_for};
use crate::layout::{self, ARRAY, CALL};

/// One more object than a page holds (`MOST` in `templates/page.rs`).
const ASKED: usize = 101;

fn constant(name: &str, sql: &str) -> String {
    layout::const_str(name, &rust::raw(sql))
}

fn table(c: &ClassView<'_>) -> String {
    let t = c.table;
    let up = c.var.to_ascii_uppercase();
    let cols: Vec<String> = c.fields.iter().map(|f| quote(&f.column.name)).collect();
    let select = format!("SELECT {} FROM {}", cols.join(", "), quote(&t.name));
    let mut s = String::from("\n");
    s.push_str(&constant(
        &format!("{up}_LIST"),
        &format!("{select} ORDER BY \"id\" LIMIT {ASKED}"),
    ));
    s.push_str(&constant(
        &format!("{up}_LIST_AFTER"),
        &format!("{select} WHERE \"id\" > $1 ORDER BY \"id\" LIMIT {ASKED}"),
    ));
    s.push_str(&constant(
        &format!("{up}_GET"),
        &format!("{select} WHERE \"id\" = $1"),
    ));
    s.push_str(&constant(
        &format!("{up}_GET_FOR_UPDATE"),
        &format!("{select} WHERE \"id\" = $1 FOR UPDATE"),
    ));
    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("${i}")).collect();
    s.push_str(&constant(
        &format!("{up}_INSERT"),
        &format!(
            "INSERT INTO {} ({}) VALUES ({})",
            quote(&t.name),
            cols.join(", "),
            placeholders.join(", ")
        ),
    ));
    let sets: Vec<String> = c
        .fields
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, f)| format!("{} = ${}", quote(&f.column.name), i + 1))
        .collect();
    let sets = if sets.is_empty() {
        "\"id\" = $1".to_string()
    } else {
        sets.join(", ")
    };
    s.push_str(&constant(
        &format!("{up}_UPDATE"),
        &format!("UPDATE {} SET {sets} WHERE \"id\" = $1", quote(&t.name)),
    ));
    if c.machine.is_none() {
        s.push_str(&constant(
            &format!("{up}_DELETE"),
            &format!("DELETE FROM {} WHERE \"id\" = $1", quote(&t.name)),
        ));
    }

    let name = &c.name;
    let var = &c.var;
    // Row to object.
    s.push_str(&format!(
        "\nfn {var}_from(row: &Row) -> Result<{name}, tokio_postgres::Error> {{\n"
    ));
    let inits: Vec<String> = c
        .fields
        .iter()
        .map(|f| {
            format!(
                "{}: row.try_get({})?",
                f.ident,
                rust::string(&f.column.name)
            )
        })
        .collect();
    s.push_str(&format!(
        "    Ok({})\n}}\n",
        layout::struct_lit(4, name, &inits)
    ));

    let db = "db: &(impl GenericClient + Sync)".to_string();
    s.push_str(&format!(
        "\n/// A page of every {}, by id, after the one given.\n",
        c.class.name
    ));
    s.push_str(&layout::signature(
        0,
        &format!("pub async fn {var}_list"),
        &[db.clone(), "after: Option<Uuid>".into()],
        &format!(" -> Result<page::Page<{name}>, ApiError>"),
    ));
    s.push_str(&format!(
        "    let rows = match after {{\n        Some(after) => db.query({up}_LIST_AFTER, &[&after]).await?,\n        None => db.query({up}_LIST, &[]).await?,\n    }};\n    let items = rows.iter().map({var}_from).collect::<Result<_, _>>()?;\n    Ok(page::Page::of(items, page::MOST, |item: &{name}| item.id))\n}}\n"
    ));

    s.push_str(&format!(
        "\n/// One {}; `lock` holds it until the transaction ends.\n",
        c.class.name
    ));
    s.push_str(&layout::signature(
        0,
        &format!("pub async fn {var}_get"),
        &[db.clone(), "id: Uuid".into(), "lock: bool".into()],
        &format!(" -> Result<{name}, ApiError>"),
    ));
    let choice = format!("if lock {{ {up}_GET_FOR_UPDATE }} else {{ {up}_GET }}");
    if choice.len() <= 50 {
        s.push_str(&format!("    let sql = {choice};\n"));
    } else {
        s.push_str(&format!(
            "    let sql = if lock {{\n        {up}_GET_FOR_UPDATE\n    }} else {{\n        {up}_GET\n    }};\n"
        ));
    }
    s.push_str(&format!(
        "    match db.query_opt(sql, &[&id]).await? {{\n        Some(row) => Ok({var}_from(&row)?),\n        None => Err(ApiError::NotFound),\n    }}\n}}\n"
    ));

    let params: Vec<String> = c
        .fields
        .iter()
        .map(|f| format!("&item.{}", f.ident))
        .collect();
    let array = layout::list(4, "[", &params, "]", ARRAY);
    let n = params.len();
    for (what, doc) in [
        ("INSERT", "Store a new"),
        ("UPDATE", "Store the changes of a"),
    ] {
        let fname = if what == "INSERT" { "insert" } else { "update" };
        s.push_str(&format!("\n/// {doc} {}.\n", c.class.name));
        s.push_str(&layout::signature(
            0,
            &format!("pub async fn {var}_{fname}"),
            &[db.clone(), format!("item: &{name}")],
            " -> Result<(), ApiError>",
        ));
        let used = if what == "UPDATE" && c.fields.len() == 1 {
            "[&item.id]".to_string()
        } else {
            array.clone()
        };
        let count = if what == "UPDATE" && c.fields.len() == 1 {
            1
        } else {
            n
        };
        s.push_str(&format!(
            "    let params: [&(dyn ToSql + Sync); {count}] = {used};\n    db.execute({up}_{what}, &params).await?;\n    Ok(())\n}}\n"
        ));
    }

    if c.machine.is_none() {
        s.push_str(&format!(
            "\n/// Delete a {}; false if there was none.\n",
            c.class.name
        ));
        s.push_str(&layout::signature(
            0,
            &format!("pub async fn {var}_delete"),
            &[db.clone(), "id: Uuid".into()],
            " -> Result<bool, ApiError>",
        ));
        s.push_str(&format!(
            "    Ok(db.execute({up}_DELETE, &[&id]).await? == 1)\n}}\n"
        ));
    }
    s
}

const ENUM_SQL: &str = r#"
impl ToSql for NAME {
    fn to_sql(&self, ty: &Type, out: &mut BytesMut) -> Result<IsNull, BoxError> {
        self.as_str().to_sql(ty, out)
    }

    fn accepts(ty: &Type) -> bool {
        <&str as ToSql>::accepts(ty)
    }

    to_sql_checked!();
}

impl<'a> FromSql<'a> for NAME {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Self, BoxError> {
        Ok(<&str as FromSql>::from_sql(ty, raw)?.parse()?)
    }

    fn accepts(ty: &Type) -> bool {
        <&str as FromSql>::accepts(ty)
    }
}
"#;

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

/// `src/store.rs`.
pub fn store_rs(view: &View<'_>) -> Result<String, CartridgeError> {
    let mut s = header_for(view);
    s.push_str(
        "//! Storage in PostgreSQL: one table per class, as in `schema.sql`.\n\
         //! Identifiers are always quoted: a table may be called `order`.\n\n",
    );
    let stored: Vec<&str> = view
        .enums
        .iter()
        .filter(|e| e.stored)
        .map(|e| e.name.as_str())
        .collect();
    let json: Vec<String> = crate::nested::roots(view)
        .iter()
        .map(|t| crate::nested::type_name(view.model, t))
        .collect();
    let typed = !stored.is_empty() || !json.is_empty();
    if typed {
        s.push_str("use bytes::BytesMut;\n");
    }
    if !typed {
        s.push_str("use tokio_postgres::types::ToSql;\n");
    } else if json.is_empty() {
        s.push_str("use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};\n");
    } else {
        s.push_str(
            "use tokio_postgres::types::{FromSql, IsNull, Json, ToSql, Type, to_sql_checked};\n",
        );
    }
    s.push_str("use tokio_postgres::{GenericClient, Row};\nuse uuid::Uuid;\n\n");
    s.push_str("use crate::error::ApiError;\n");
    let mut names: Vec<String> = view.classes.iter().map(|c| c.name.clone()).collect();
    names.extend(stored.iter().map(|n| n.to_string()));
    names.extend(json.iter().cloned());
    for c in &view.classes {
        for q in crate::query::of(view, c) {
            if q.selects.is_some() && crate::query::asked(q) {
                names.push(crate::query::params_name(c, q));
            }
        }
    }
    names.sort_unstable();
    let import = layout::use_list("crate::model::", &names);
    s.push_str(&import);
    s.push('\n');
    s.push_str("use crate::page;\n");
    if typed {
        s.push_str("\ntype BoxError = Box<dyn std::error::Error + Sync + Send>;\n");
    }
    for e in &stored {
        s.push_str(&ENUM_SQL.replace("NAME", e));
    }
    for t in &json {
        s.push_str(&crate::nested::JSON_SQL.replace("NAME", t));
    }
    for c in &view.classes {
        s.push_str(&table(c));
        s.push_str(&by_link(c, &lookups(view, c)?));
        s.push_str(&crate::query::store_part(view, c)?);
    }
    let _ = CALL;
    Ok(s)
}
