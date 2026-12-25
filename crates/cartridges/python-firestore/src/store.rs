//! `store.py`: the `Store`, its transactions, and one repository per class
//! with the model's queries as methods. The only module that imports the
//! Firestore client.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::Schema;
use crate::layout::{self, Py};
use crate::python::{
    HEADER, def, doc, import_from, key_type, lit, path_text, py_type, tuple, value, wrapped,
};
use crate::queries::{Query, Scope};

/// The clause of the comprehensions that read a query's answers.
const STREAM: &str = "snap in query.stream()";

const METHODS: [&str; 5] = ["create", "get", "list", "update", "delete"];

pub(crate) fn store(s: &Schema) -> String {
    let database = match &s.context {
        Some((m, f)) => format!(
            "The database of each call is the one the context function `{m}:{f}` gives (`access.DEFAULT_DATABASE` when it gives none)."
        ),
        None => "Every call goes to the store's database (`access.DEFAULT_DATABASE` unless the store is made with another).".to_string(),
    };
    let mut out = doc(
        &format!(
            "Firestore repositories of the model {} (version {}).\n\n{HEADER}\n\nEvery write is checked against the model first (`contract`), runs in a transaction, and fails without writing anything when it is refused. {database}",
            s.model, s.version
        ),
        "",
    );
    out.push_str("\nfrom __future__ import annotations\n\n");
    out.push_str("from collections.abc import Callable, Iterable, Mapping, Sequence\n");
    if crate::rights::on(s) {
        out.push_str("from dataclasses import replace\n");
    }
    out.push_str(&crate::python::import_times(s.queries.iter().flat_map(
        |q| {
            let fields = &s.collections[q.target].fields;
            let projected = q
                .projection
                .iter()
                .filter_map(|(name, _)| fields.iter().find(|f| &f.value.name == name));
            q.params.iter().chain(projected.map(|f| &f.value))
        },
    )));
    out.push_str("from typing import Any, TypeVar\n\n");
    out.push_str("from google.cloud import firestore\n");
    out.push_str("from google.cloud.firestore_v1.base_query import FieldFilter\n\n");
    // The profile's context module is the application's own: first party,
    // after the third-party modules, as isort sorts them.
    if let Some((m, f)) = &s.context {
        out.push_str(&import_from(m, &[format!("{f} as _context")]));
        out.push('\n');
    }
    out.push_str("from . import access, contract, model, paths\n");
    out.push_str(&import_from(
        ".contract",
        &[
            "ConflictError",
            "DeniedError",
            "InvalidError",
            "NotFoundError",
            "Page",
            "Read",
            "RefusedError",
            "Shape",
            "Value",
        ]
        .into_iter()
        .filter(|n| *n != "DeniedError" || crate::rights::on(s))
        .filter(|n| *n != "Page" || paged(s))
        .map(String::from)
        .collect::<Vec<_>>(),
    ));
    out.push_str(&import_from(".model", &imports(s)));
    out.push('\n');
    let _ = writeln!(
        out,
        "T = TypeVar(\"T\")\n\n\
         # The most documents a write changes besides its own: a transaction\n\
         # holds at most 500 writes.\n\
         MAX_COPIES = {}\n",
        crate::MAX_COPIES
    );
    parameters(s, &mut out);
    out.push_str(HELPERS);
    if paged(s) {
        out.push_str(&page_helpers());
    }
    if crate::rights::on(s) {
        out.push_str(&crate::rights::helpers());
    }
    out.push_str(&store_class(s));
    for (i, _) in s.collections.iter().enumerate() {
        out.push_str(&repository(s, i));
    }
    out
}

/// The names `store.py` takes from `model.py`: the classes, and the
/// enumerations its signatures name.
fn imports(s: &Schema) -> Vec<String> {
    let mut names: BTreeSet<String> = s.collections.iter().map(|c| c.class.clone()).collect();
    for q in &s.queries {
        for p in &q.params {
            if let Some(e) = &p.enumeration {
                names.insert(e.clone());
            }
        }
        if let Some((field, _)) = &q.projection
            && let Some(f) = s.collections[q.target]
                .fields
                .iter()
                .find(|f| &f.value.name == field)
            && let Some(e) = &f.value.enumeration
        {
            names.insert(e.clone());
        }
    }
    names.into_iter().collect()
}

/// The contracts of the queries' parameters.
fn parameters(s: &Schema, out: &mut String) {
    out.push_str(
        "# The parameters of each query, checked before it runs.\n\
         PARAMETERS: dict[str, tuple[Value, ...]] = {\n",
    );
    for q in &s.queries {
        let values = layout::tuple(q.params.iter().map(value).collect());
        let key = format!("{}: ", lit(&q.name));
        out.push_str(&layout::lines(&values, "    ", &key, ","));
    }
    if s.queries.is_empty() {
        out.truncate(out.len() - 2);
        out.push_str("{}\n\n\n");
    } else {
        out.push_str("}\n\n\n");
    }
}

const HELPERS: &str = r#"def _check(query: str, given: Iterable[Any]) -> None:
    for v, x in zip(PARAMETERS[query], given, strict=True):
        contract.check(v, x)


def _collection(shape: Shape, parent: str | None) -> str:
    return shape.collection if parent is None else f"{parent}/{shape.collection}"


def _require(client: Any, tx: Any, path: str) -> dict[str, Any]:
    """The data of a document that must exist."""
    snap = client.document(path).get(transaction=tx)
    if not snap.exists:
        raise NotFoundError(f"no document at {path}")
    return snap.to_dict() or {}


def _token(shape: Shape, snap: Any) -> Any:
    if shape.concurrency == "update-time":
        return snap.update_time
    if shape.concurrency == "version":
        return (snap.to_dict() or {}).get(contract.VERSION)
    return None


def _wrap(shape: Shape, cls: type[T], snap: Any) -> Read[T]:
    value = contract.value_of(shape, cls, snap.to_dict() or {})
    return Read(value, snap.id, snap.reference.path, _token(shape, snap))


def _referrers(
    client: Any, tx: Any, shape: Shape, field: str, path: str, limit: int
) -> list[Any]:
    """The documents of `shape` whose `field` refers to `path`, at most `limit`."""
    if shape.parent is None:
        source = client.collection(shape.collection)
    else:
        source = client.collection_group(shape.collection)
    query = source.where(filter=FieldFilter(field, "==", path)).limit(limit)
    return list(query.get(transaction=tx))


def _fill(client: Any, tx: Any, shape: Shape, data: dict[str, Any]) -> None:
    """Check that the documents `data` refers to exist, and copy their values."""
    for f in shape.fields:
        if f.kind != "reference" or f.name not in data:
            continue
        path = data[f.name]
        source = {} if path is None else _require(client, tx, path)
        for c in shape.copies:
            if c.reference == f.name:
                data[c.field] = source.get(c.attr)


def _dependents(
    client: Any, tx: Any, shape: Shape, path: str, data: Mapping[str, Any]
) -> list[tuple[Any, dict[str, Any]]]:
    """The documents keeping copies of values `data` changes, with their new
    copies; RefusedError when there are more than a transaction can write."""
    out: list[tuple[Any, dict[str, Any]]] = []
    for other in model.SHAPES.values():
        mine = [c for c in other.copies if c.source == shape.name]
        for reference in sorted({c.reference for c in mine}):
            given = [c for c in mine if c.reference == reference and c.attr in data]
            change = {c.field: data[c.attr] for c in given}
            if not change:
                continue
            for doc in _referrers(client, tx, other, reference, path, MAX_COPIES + 1):
                out.append((doc.reference, change))
            if len(out) > MAX_COPIES:
                more = f"more than {MAX_COPIES} documents copy what this changes"
                raise RefusedError(f"{path}: {more}")
    return out


"#;

fn store_class(s: &Schema) -> String {
    let mut out = String::from(
        "class Store:\n\
         \x20   \"\"\"The repositories of the model, on one Google Cloud project.\n\n\
         \x20   `client_factory(database)` makes the client of a database (tests give\n\
         \x20   the emulator's); by default `firestore.Client(project, database=…)`.\n\
         \x20   \"\"\"\n\n\
         \x20   def __init__(\n\
         \x20       self,\n\
         \x20       project: str | None = None,\n\
         \x20       *,\n\
         \x20       database: str = access.DEFAULT_DATABASE,\n\
         \x20       client_factory: Callable[[str], Any] | None = None,\n\
         \x20   ) -> None:\n\
         \x20       self._project = project\n\
         \x20       self._database = database\n\
         \x20       self._factory = client_factory\n\
         \x20       self._clients: dict[str, Any] = {}\n",
    );
    for c in &s.collections {
        let _ = writeln!(out, "        self.{} = {}Repository(self)", c.name, c.class);
    }
    let given = if s.context.is_some() {
        "_context(access.Request(cls, action))"
    } else {
        "None"
    };
    let _ = write!(
        out,
        "\n    def client(self, cls: str, action: str) -> Any:\n\
         \x20       \"\"\"The client of the database a call goes to, once the caller may\n\
         \x20       make it (`action` is read or write).\"\"\"\n\
         \x20       given = {given}\n\
         \x20       tenant = access.resolve(given, self._database)\n"
    );
    if crate::rights::on(s) {
        out.push_str(&crate::rights::checked(STORE_METHODS));
        let methods = crate::rights::store_methods(given);
        out.truncate(out.len() - 1);
        out.push_str(&methods);
        out.push('\n');
    } else {
        out.push_str(STORE_METHODS);
    }
    out
}

const STORE_METHODS: &str = r#"        access.authorize(tenant, cls, action)
        database = tenant.database or self._database
        client = self._clients.get(database)
        if client is None:
            if self._factory is not None:
                client = self._factory(database)
            else:
                client = firestore.Client(project=self._project, database=database)
            self._clients[database] = client
        return client

    def create_document(
        self, shape: Shape, cls: type[T], parent: str | None, value: T
    ) -> Read[T]:
        """Create a document; ConflictError if it exists, NotFoundError without
        its parent or a document it refers to."""
        if not isinstance(value, cls):
            raise InvalidError(f"a {shape.name} is made from a {cls.__name__}")
        data = contract.document(shape, value)
        key = contract.key_of(shape, value)
        client = self.client(shape.name, "write")
        where = _collection(shape, parent)
        ref = client.collection(where).document(key)

        @firestore.transactional  # type: ignore[untyped-decorator, misc, unused-ignore]
        def run(tx: Any) -> None:
            if parent is not None:
                _require(client, tx, parent)
            _fill(client, tx, shape, data)
            if ref.get(transaction=tx).exists:
                raise ConflictError(f"{ref.path} exists already")
            tx.create(ref, data)

        run(client.transaction())
        return _wrap(shape, cls, ref.get())

    def get_document(self, shape: Shape, cls: type[T], path: str) -> Read[T] | None:
        """The document at `path`, or None."""
        snap = self.client(shape.name, "read").document(path).get()
        return _wrap(shape, cls, snap) if snap.exists else None

    def list_documents(
        self, shape: Shape, cls: type[T], parent: str | None
    ) -> list[Read[T]]:
        """Every document of a collection, by key."""
        client = self.client(shape.name, "read")
        query = client.collection(_collection(shape, parent)).order_by("__name__")
        return [_wrap(shape, cls, snap) for snap in query.stream()]

    def update_document(
        self,
        shape: Shape,
        cls: type[T],
        path: str,
        given: Mapping[str, Any],
        token: Any,
    ) -> Read[T]:
        """Change some values; ConflictError if the document changed since `token`
        was read, NotFoundError if it does not exist."""
        data = contract.changes(shape, given)
        client = self.client(shape.name, "write")
        ref = client.document(path)

        @firestore.transactional  # type: ignore[untyped-decorator, misc, unused-ignore]
        def run(tx: Any) -> None:
            snap = ref.get(transaction=tx)
            if not snap.exists:
                raise NotFoundError(f"no document at {path}")
            contract.check_token(shape, token, _token(shape, snap))
            contract.check_owners(shape, {**(snap.to_dict() or {}), **data})
            _fill(client, tx, shape, data)
            copies = _dependents(client, tx, shape, path, data)
            if shape.concurrency == "version":
                version = (snap.to_dict() or {}).get(contract.VERSION, 0)
                data[contract.VERSION] = version + 1
            tx.update(ref, data)
            for other, change in copies:
                tx.update(other, change)

        run(client.transaction())
        return _wrap(shape, cls, ref.get())

    def delete_document(self, shape: Shape, path: str, token: Any) -> bool:
        """Delete a document: False when there is none. RefusedError while it has
        parts or another document refers to it; ConflictError if it changed since
        `token` (when given) was read."""
        client = self.client(shape.name, "write")
        ref = client.document(path)

        @firestore.transactional  # type: ignore[untyped-decorator, misc, unused-ignore]
        def run(tx: Any) -> bool:
            snap = ref.get(transaction=tx)
            if not snap.exists:
                return False
            if token is not None:
                contract.check_token(shape, token, _token(shape, snap))
            for part in shape.parts:
                if list(ref.collection(part).limit(1).get(transaction=tx)):
                    raise RefusedError(f"{path} has {part}: delete them first")
            for other in model.SHAPES.values():
                for f in other.fields:
                    refers = f.target == shape.name
                    if refers and _referrers(client, tx, other, f.name, path, 1):
                        raise RefusedError(f"a {other.name} refers to {path}")
            tx.delete(ref)
            return True

        return bool(run(client.transaction()))


"#;

/// The parameters naming a document of collection `i` and its parents
/// (`telescope: str, campaign: str`), and the names alone.
fn keys(s: &Schema, i: usize) -> (Vec<String>, Vec<String>) {
    let chain = s.chain(i);
    let typed = chain
        .iter()
        .map(|j| {
            let c = &s.collections[*j];
            format!("{}: {}", c.var, key_type(c))
        })
        .collect();
    let names = chain
        .iter()
        .map(|j| s.collections[*j].var.clone())
        .collect();
    (typed, names)
}

fn signature(name: &str, params: &[String], result: &str) -> String {
    let all: Vec<String> = std::iter::once("self".to_string())
        .chain(params.iter().cloned())
        .collect();
    def("    ", name, &all, result)
}

fn repository(s: &Schema, i: usize) -> String {
    let c = &s.collections[i];
    let (typed, names) = keys(s, i);
    let parent_typed = &typed[..typed.len() - 1];
    let parent_names = &names[..names.len() - 1];
    let path = format!(
        "        path = paths.{}_path({})\n",
        c.var,
        names.join(", ")
    );
    let (parent, where_) = match c.parent {
        Some(p) => (
            format!(
                "        parent = paths.{}_path({})\n",
                s.collections[p].var,
                parent_names.join(", ")
            ),
            "parent",
        ),
        None => (String::new(), "None"),
    };
    let cls = &c.class;
    let shape = format!("model.{}", c.shape);
    let mut out = format!("class {cls}Repository:\n");
    out.push_str(&doc(
        &format!(
            "The {} at `{}`.{}",
            // The profile's collection name when it gives one: the default
            // plural is spelling only (`hypothesises`).
            c.name.replace('_', " "),
            path_text(s, i),
            if c.immutable {
                " Created once, never updated."
            } else {
                ""
            }
        ),
        "    ",
    ));
    out.push_str(
        "\n    def __init__(self, store: Store) -> None:\n        self._store = store\n\n",
    );
    let mut with_value = parent_typed.to_vec();
    with_value.push(format!("value: {cls}"));
    let with_value = crate::rights::with_caller(s, with_value);
    out.push_str(&signature("create", &with_value, &format!("Read[{cls}]")));
    let article = qed_model::naming::article(cls, false);
    out.push_str(&doc(
        &format!("Create {article} {cls}; ConflictError if it exists."),
        "        ",
    ));
    out.push_str(&parent);
    out.push_str(&wrapped(
        "        ",
        "return self._store.create_document",
        &crate::rights::args(
            s,
            vec![shape.clone(), cls.clone(), where_.into(), "value".into()],
        ),
    ));
    out.push('\n');
    let get = crate::rights::with_caller(s, typed.clone());
    out.push_str(&signature("get", &get, &format!("Read[{cls}] | None")));
    out.push_str(&doc(&format!("The {cls}, or None."), "        "));
    out.push_str(&path);
    out.push_str(&wrapped(
        "        ",
        "return self._store.get_document",
        &crate::rights::args(s, vec![shape.clone(), cls.clone(), "path".into()]),
    ));
    out.push('\n');
    out.push_str(&signature(
        "list",
        &crate::rights::with_caller(s, parent_typed.to_vec()),
        &format!("Sequence[Read[{cls}]]"),
    ));
    out.push_str(&doc(
        &format!(
            "Every {cls}{}, by key.",
            match c.parent {
                Some(p) => format!(
                    " of {} {}",
                    qed_model::naming::article(&s.collections[p].class, false),
                    s.collections[p].class
                ),
                None => String::new(),
            }
        ),
        "        ",
    ));
    out.push_str(&parent);
    out.push_str(&wrapped(
        "        ",
        "return self._store.list_documents",
        &crate::rights::args(s, vec![shape.clone(), cls.clone(), where_.into()]),
    ));
    out.push('\n');
    if !c.immutable {
        let mut params = typed.clone();
        params.push("changes: Mapping[str, Any]".into());
        params.push("*".into());
        params.push("token: Any = None".into());
        let params = crate::rights::with_caller(s, params);
        out.push_str(&signature("update", &params, &format!("Read[{cls}]")));
        out.push_str(&doc(
            if c.concurrency == qed_mda::firestore::Concurrency::None {
                "Change some values (the last write wins: no token)."
            } else {
                "Change some values, with the token `get` gave; ConflictError if the document changed since."
            },
            "        ",
        ));
        out.push_str(&path);
        out.push_str(&wrapped(
            "        ",
            "return self._store.update_document",
            &crate::rights::args(
                s,
                vec![
                    shape.clone(),
                    cls.clone(),
                    "path".into(),
                    "changes".into(),
                    "token".into(),
                ],
            ),
        ));
        out.push('\n');
    }
    let mut params = typed.clone();
    params.push("*".into());
    params.push("token: Any = None".into());
    let params = crate::rights::with_caller(s, params);
    out.push_str(&signature("delete", &params, "bool"));
    out.push_str(&doc(
        &format!("Delete the {cls}: False when there is none."),
        "        ",
    ));
    out.push_str(&path);
    out.push_str(&wrapped(
        "        ",
        "return self._store.delete_document",
        &crate::rights::args(s, vec![shape.clone(), "path".into(), "token".into()]),
    ));
    out.push('\n');
    for (field, o) in &c.owners {
        out.push_str(&owner_method(s, i, field, *o));
    }
    for q in s.queries.iter().filter(|q| q.owner == i) {
        out.push_str(&query_method(s, q));
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    if i + 1 < s.collections.len() {
        out.push_str("\n\n");
    }
    out
}

/// `of_floor`: the objects of a class that belongs to one of its owners
/// (`A Load belongs to a Floor or a Wall.`) that belong to one owner, given
/// by its path, across every parent of the class's collection.
fn owner_method(s: &Schema, i: usize, field: &str, o: usize) -> String {
    let c = &s.collections[i];
    let owner = &s.collections[o];
    let cls = &c.class;
    let mut out = signature(
        &format!("of_{field}"),
        &crate::rights::with_caller(s, vec![format!("{field}: str")]),
        &format!("Sequence[Read[{cls}]]"),
    );
    out.push_str(&doc(
        &format!(
            "The {} that belong to the {} at the path `{field}` (as `paths.{}_path` gives it).",
            c.name.replace('_', " "),
            owner.class,
            owner.var
        ),
        "        ",
    ));
    out.push_str(&wrapped(
        "        ",
        "client = self._store.client",
        &[lit(cls), lit("read")],
    ));
    // A subcollection is read across its parents; its reference fields have
    // collection-group indexes ([`crate::queries::indexes`]).
    out.push_str(&wrapped(
        "        ",
        if c.parent.is_some() {
            "query = client.collection_group"
        } else {
            "query = client.collection"
        },
        &[lit(&c.name)],
    ));
    let filter = layout::call(
        "FieldFilter",
        vec![
            lit(field).into(),
            lit("==").into(),
            field.to_string().into(),
        ],
    );
    let call = layout::call("query.where", vec![layout::keyword("filter", filter)]);
    out.push_str(&layout::statement("        ", "query = ", &call));
    out.push_str("        query = query.order_by(\"__name__\")\n");
    let stream = crate::rights::stream(s, cls, &mut out);
    let wrap = layout::call(
        "_wrap",
        vec![
            format!("model.{}", c.shape).into(),
            cls.clone().into(),
            "snap".into(),
        ],
    );
    let values = layout::list_for(wrap, stream);
    out.push_str(&layout::statement("        ", "return ", &values));
    out.push('\n');
    out
}

/// The name of a query method that is not taken by the repository's own.
pub(crate) fn free(name: &str) -> bool {
    !METHODS.contains(&name)
}

/// Whether some query gives its answers in pages.
fn paged(s: &Schema) -> bool {
    s.queries.iter().any(|q| q.page.is_some())
}

/// The value a query in pages is ordered by, as `model.py` states it.
fn order_value(s: &Schema, q: &Query) -> (String, bool) {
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
fn page_helpers() -> String {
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

fn query_method(s: &Schema, q: &Query) -> String {
    let t = &s.collections[q.target];
    let mut params = Vec::new();
    let mut names = Vec::new();
    if q.scope == Scope::Parent {
        let (typed, n) = keys(s, q.owner);
        params.extend(typed);
        names.extend(n);
    }
    for p in &q.params {
        params.push(format!("{}: {}", p.name, py_type(p)));
    }
    let result = match &q.projection {
        Some((field, _)) => {
            let f = t.fields.iter().find(|f| &f.value.name == field);
            let ty = f.map_or_else(|| "Any".into(), |f| py_type(&f.value));
            format!("Sequence[{ty}]")
        }
        None if q.page.is_some() => format!("Page[Read[{}]]", t.class),
        None => format!("Sequence[Read[{}]]", t.class),
    };
    if q.page.is_some() {
        params.push("*".into());
        params.push("limit: int | None = None".into());
        params.push("after: str | None = None".into());
    }
    let params = crate::rights::with_caller(s, params);
    let mut out = signature(&q.name, &params, &result);
    out.push_str(&doc(
        &format!(
            "{} (query `{}`).",
            q.description.as_deref().map_or_else(
                || "The answers".to_string(),
                |d| d.trim_end_matches('.').to_string()
            ),
            q.words
        ),
        "        ",
    ));
    if !q.params.is_empty() {
        let given: Vec<String> = q.params.iter().map(|p| p.name.clone()).collect();
        let check = layout::call("_check", vec![lit(&q.name).into(), tuple(&given)]);
        out.push_str(&layout::statement("        ", "", &check));
    }
    // The document the query is for: what the caller's right may be read at.
    if q.scope == Scope::Parent {
        out.push_str(&wrapped(
            "        ",
            &format!("parent = paths.{}_path", s.collections[q.owner].var),
            &names,
        ));
    }
    crate::rights::ask(s, q, &mut out);
    if let Some(most) = q.page {
        let _ = writeln!(out, "        limit = contract.page_size(limit, {most})");
    }
    if !q.branches.is_empty() {
        out.push_str(&crate::fanout::body(s, q));
        out.push('\n');
        return out;
    }
    out.push_str(&wrapped(
        "        ",
        "client = self._store.client",
        &[lit(&t.class), lit("read")],
    ));
    match q.scope {
        Scope::Collection => {
            out.push_str(&wrapped(
                "        ",
                "query = client.collection",
                &[lit(&t.name)],
            ));
        }
        Scope::Group => {
            out.push_str(&wrapped(
                "        ",
                "query = client.collection_group",
                &[lit(&t.name)],
            ));
        }
        Scope::Parent => {
            out.push_str("        _require(client, None, parent)\n");
            out.push_str(&wrapped(
                "        ",
                "query = client.collection",
                &[format!("parent + {}", lit(&format!("/{}", t.name)))],
            ));
        }
    }
    for f in &q.filters {
        let filter = layout::call(
            "FieldFilter",
            vec![
                lit(&f.field).into(),
                lit(f.op).into(),
                f.operand.clone().into(),
            ],
        );
        let call = layout::call("query.where", vec![layout::keyword("filter", filter)]);
        out.push_str(&layout::statement("        ", "query = ", &call));
    }
    if q.page.is_some() {
        out.push_str(&first(s, q, "        "));
        out.push_str("        snaps = list(query.stream())\n");
        out.push_str(&page(s, q, "snaps"));
        out.push('\n');
        return out;
    }
    if let Some((key, descending)) = &q.order {
        if *descending {
            out.push_str(&wrapped(
                "        ",
                "query = query.order_by",
                &[lit(key), "direction=firestore.Query.DESCENDING".into()],
            ));
            out.push_str("        query = query.order_by(\"__name__\")\n");
        } else {
            let _ = writeln!(out, "        query = query.order_by({})", lit(key));
        }
    }
    match &q.projection {
        Some((field, distinct)) => {
            let select = layout::call("query.select", vec![layout::list(vec![lit(field).into()])]);
            out.push_str(&layout::statement("        ", "query = ", &select));
            let mut get = Py::from(format!("snap.get({})", lit(field)));
            // A date comes back from its stored text.
            if t.fields
                .iter()
                .any(|f| &f.value.name == field && f.value.kind == crate::Kind::Date)
            {
                get = layout::call(
                    "contract.loaded",
                    vec![
                        format!("model.{}.field({})", t.shape, lit(field)).into(),
                        get,
                    ],
                );
            }
            let values = if *distinct {
                layout::call_for("contract.distinct", get, STREAM)
            } else {
                layout::list_for(get, STREAM)
            };
            out.push_str(&layout::statement("        ", "return ", &values));
        }
        None => {
            let wrap = layout::call(
                "_wrap",
                vec![
                    format!("model.{}", t.shape).into(),
                    t.class.clone().into(),
                    "snap".into(),
                ],
            );
            let values = layout::list_for(wrap, STREAM);
            out.push_str(&layout::statement("        ", "return ", &values));
        }
    }
    out.push('\n');
    out
}
