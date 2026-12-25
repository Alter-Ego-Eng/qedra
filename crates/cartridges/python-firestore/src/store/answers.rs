//! What a query answers with when it is not every document in a sequence: a
//! page (`in pages of at most 50`), or rows of a document and the one beside
//! it (`each use of the uses with its run`).

use std::fmt::Write as _;

use crate::Schema;
use crate::layout;
use crate::python::{def, doc, lit, wrapped};
use crate::queries::{Beside, Query, Scope};

/// The function that reads the documents beside answers.
pub(super) const LINKED: &str = r#"def _linked(client: Any, snaps: Iterable[Any], field: str) -> dict[str, Any]:
    """The documents the references `field` lead to, by path, each read once and
    all together; NotFoundError when one is gone."""
    paths = {snap.get(field) for snap in snaps} - {None}
    refs = [client.document(path) for path in sorted(paths)]
    found = {snap.reference.path: snap for snap in client.get_all(refs) if snap.exists}
    for path in sorted(paths - found.keys()):
        raise NotFoundError(f"no document at {path}")
    return found


"#;

/// The value rows with an optional document beside them are ordered by.
pub(super) const VALUE: &str = r#"def _value(read: Any, name: str) -> Any:
    return getattr(read.value, name)


"#;

/// The class of a query's rows: `RunsUsingRow`.
pub(super) fn row_name(q: &Query) -> String {
    let words = q.name.split('_').filter(|w| !w.is_empty());
    let camel: String = words.map(|w| w[..1].to_uppercase() + &w[1..]).collect();
    camel + "Row"
}

/// `RunsUsingRow`: an answer and the document beside it.
pub(super) fn row(s: &Schema, q: &Query) -> String {
    let Some(b) = &q.beside else {
        return String::new();
    };
    let t = &s.collections[q.target];
    let c = &s.collections[b.collection];
    let mut out = format!("@dataclass(frozen=True)\nclass {}:\n", row_name(q));
    out.push_str(&doc(
        &format!(
            "An answer of the query `{}`: the {} with its {}.",
            q.words, b.answer, b.field
        ),
        "    ",
    ));
    let none = if b.optional { " | None" } else { "" };
    let _ = write!(
        out,
        "\n    {}: Read[{}]\n    {}: Read[{}]{none}\n\n\n",
        b.answer, t.class, b.field, c.class
    );
    out
}

/// The rows of a query, its filters applied: the documents beside read
/// together, then the rows in their order.
pub(super) fn rows(s: &Schema, q: &Query, b: &Beside) -> String {
    let t = &s.collections[q.target];
    let c = &s.collections[b.collection];
    let mut out = String::from("        snaps = list(query.stream())\n");
    if b.key.is_some() && q.order.is_some() {
        // Firestore ordered them by the field an inequality filters: rows
        // with equal keys are told apart by path, as everywhere.
        out.push_str("        snaps.sort(key=lambda snap: snap.reference.path.split(\"/\"))\n");
    }
    out.push_str(&wrapped(
        "        ",
        "client = self._store.client",
        &[lit(&c.class), lit("read")],
    ));
    let _ = writeln!(
        out,
        "        beside = _linked(client, snaps, {})",
        lit(&b.field)
    );
    let wrap = |shape: &str, class: &str, snap: String| {
        layout::call(
            "_wrap",
            vec![
                format!("model.{shape}").into(),
                class.to_string().into(),
                snap.into(),
            ],
        )
    };
    let _ = writeln!(out, "        rows: list[{}] = []", row_name(q));
    out.push_str("        for snap in snaps:\n");
    out.push_str(&layout::statement(
        "            ",
        &format!("{} = ", b.answer),
        &wrap(&t.shape, &t.class, "snap".into()),
    ));
    let other = wrap(&c.shape, &c.class, "found".into());
    let _ = writeln!(
        out,
        "            found = beside.get(snap.get({}))",
        lit(&b.field)
    );
    if b.optional {
        let _ = writeln!(
            out,
            "            {}: Read[{}] | None = None",
            b.field, c.class
        );
        out.push_str("            if found is not None:\n");
        out.push_str(&layout::statement(
            "                ",
            &format!("{} = ", b.field),
            &other,
        ));
    } else {
        out.push_str(&layout::statement(
            "            ",
            &format!("{} = ", b.field),
            &other,
        ));
    }
    let row = layout::call(
        row_name(q).as_str(),
        vec![
            layout::keyword(&b.answer, b.answer.clone()),
            layout::keyword(&b.field, b.field.clone()),
        ],
    );
    out.push_str(&layout::statement(
        "            ",
        "",
        &layout::call("rows.append", vec![row]),
    ));
    if let Some((key, descending)) = &b.key {
        // Python's sort keeps equal rows as they were, by path; rows with
        // nothing beside them come last.
        let value = if b.optional {
            format!("lambda row: _value(row.{}, {})", b.field, lit(key))
        } else {
            format!("lambda row: row.{}.value.{key}", b.field)
        };
        let mut args = vec![layout::keyword("key", value)];
        if *descending {
            args.push(layout::keyword("reverse", "True"));
        }
        if b.optional {
            let _ = writeln!(
                out,
                "        rest = [row for row in rows if row.{} is None]\n        rows = [row for row in rows if row.{} is not None]",
                b.field, b.field
            );
        }
        out.push_str(&layout::statement(
            "        ",
            "",
            &layout::call("rows.sort", args),
        ));
        if b.optional {
            out.push_str("        return rows + rest\n");
            return out;
        }
    }
    out.push_str("        return rows\n");
    out
}

/// Whether some query gives its answers in pages.
pub(super) fn paged(s: &Schema) -> bool {
    s.queries.iter().any(|q| q.page.is_some())
}

/// The value a query in pages is ordered by, as `model.py` states it.
pub(super) fn order_value(s: &Schema, q: &Query) -> (String, bool) {
    let (key, descending) = q.order.as_ref().expect("the gate orders pages (Q.Page)");
    let shape = &s.collections[q.target].shape;
    (format!("model.{shape}.field({})", lit(key)), *descending)
}

/// Of a query in pages: its order, equal values by path, the first answers
/// after the last page and one more, which tells whether others follow.
/// Nothing for other queries.
pub(crate) fn first(s: &Schema, q: &Query, indent: &str) -> String {
    if q.page.is_none() {
        return String::new();
    }
    let (value, descending) = order_value(s, q);
    let parent = if q.scope == Scope::Parent {
        "parent"
    } else {
        "None"
    };
    let args = vec![
        "client".into(),
        "query".into(),
        value.into(),
        if descending { "True" } else { "False" }.into(),
        lit(&s.collections[q.target].name).into(),
        parent.into(),
        "after".into(),
    ];
    let query = layout::call("_from", args);
    let mut out = layout::statement(indent, "query = ", &query);
    let _ = writeln!(out, "{indent}query = query.limit(limit + 1)");
    out
}

/// `return _page(…)`: the page made of `snaps`.
pub(crate) fn page(s: &Schema, q: &Query, snaps: &str) -> String {
    let t = &s.collections[q.target];
    let (key, _) = q.order.as_ref().expect("the gate orders pages (Q.Page)");
    let args = vec![
        format!("model.{}", t.shape).into(),
        t.class.clone().into(),
        lit(key).into(),
        snaps.into(),
        "limit".into(),
    ];
    layout::statement("        ", "return ", &layout::call("_page", args))
}

/// The functions of the store that queries in pages share.
pub(super) fn page_helpers() -> String {
    let mut out = def(
        "",
        "_from",
        &[
            "client: Any".into(),
            "query: Any".into(),
            "v: Value".into(),
            "descending: bool".into(),
            "collection: str".into(),
            "parent: str | None".into(),
            "after: str | None".into(),
        ],
        "Any",
    );
    out.push_str(
        r#"    """The query in its order, equal values by path, going on after a page."""
    way = firestore.Query.DESCENDING if descending else firestore.Query.ASCENDING
    query = query.order_by(v.name, direction=way).order_by("__name__")
    if after is None:
        return query
    key, path = contract.position(v, collection, parent, after)
    return query.start_after({v.name: key, "__name__": client.document(path)})


"#,
    );
    out.push_str(&def(
        "",
        "_page",
        &[
            "shape: Shape".into(),
            "cls: type[T]".into(),
            "key: str".into(),
            "snaps: Sequence[Any]".into(),
            "limit: int".into(),
        ],
        "Page[Read[T]]",
    ));
    out.push_str(
        r#"    """The page of the first `limit` documents, and where to go on when there are
    more."""
    items = [_wrap(shape, cls, snap) for snap in snaps[:limit]]
    if len(snaps) <= limit:
        return Page(items, None)
    last = snaps[limit - 1]
    return Page(items, contract.cursor(last.get(key), last.reference.path))


"#,
    );
    out
}
