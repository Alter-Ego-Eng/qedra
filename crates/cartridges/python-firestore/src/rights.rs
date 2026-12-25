//! Who may do what (roadmap step 36): the model's actors and rights,
//! enforced by the store on every call.
//!
//! Every repository method takes the caller's identity (`caller`, the
//! subject authentication gave, or `access.SERVER` for the server acting on
//! its own; a missing identity is refused, never taken for the server). A call is allowed when one of the rights of its class and action
//! (or of its query) lets the caller: the caller holds the right's actor, or
//! an actor that is a kind of it, on the document the right is about (the
//! document itself, the one a reference field leads to, its parent's), or
//! everywhere (an actor named by the caller's credentials, the tenant's
//! roles, or held by every caller). Holding is read in Firestore inside the
//! write's transaction: a field of the document, or a document of its
//! subcollection whose fields name the caller and meet the holder's
//! condition (`teams/T/members` where `user == caller` and `role ==
//! "Editor"`). A refused call raises `DeniedError` before anything is
//! written; a list leaves out what the caller may not read.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::bounded::unsupported;
use qed_mda::firestore::{Firestore, FirestoreClients};
use qed_model::ir::{BinaryOp, Expr, Model, TypeRef};

use crate::layout::{self, Py};
use crate::python::{def, lit};
use crate::{Schema, py_name};

/// Who holds an actor (`access.Holder`).
pub(crate) struct Holder {
    /// The class on whose documents it is held; none: every caller.
    pub cls: Option<String>,
    pub user: Option<String>,
    /// The subcollection whose documents name the callers.
    pub parts: Option<String>,
    /// Fields and the Python literals they equal.
    pub values: Vec<(String, String)>,
}

/// A right on a class's action (`access.Right`).
#[derive(Clone)]
pub(crate) struct ClassRight {
    pub actor: String,
    /// The class of the document on which the actor is held; none:
    /// everywhere.
    pub on: Option<String>,
    /// The reference field leading to it; none: the document itself or one
    /// it is in.
    pub via: Option<String>,
    /// How many documents up the field is read, or the actor held: 0 for the
    /// document itself, 1 for its parent.
    pub up: usize,
}

/// A right to ask a query (`access.QueryRight`).
pub(crate) struct QueryRight {
    pub actor: String,
    /// The documents asked about on which, or at an end of which, the actor
    /// is held: the parameter naming each, and where to look from it.
    pub objects: Vec<(String, ClassRight)>,
    pub caller: Option<String>,
}

/// The model's actors and rights, as the store checks them.
pub(crate) struct Rights {
    /// Per actor: who holds it (none: the caller's credentials).
    pub holders: BTreeMap<String, Vec<Holder>>,
    /// Per actor: itself and the actors that are a kind of it.
    pub specific: BTreeMap<String, BTreeSet<String>>,
    /// Per class and action.
    pub rights: BTreeMap<(String, String), Vec<ClassRight>>,
    /// Per query method.
    pub queries: BTreeMap<String, Vec<QueryRight>>,
}

/// The actors `a` is a kind of, with itself.
fn generals(model: &Model, a: &str) -> Vec<String> {
    let mut out = vec![a.to_string()];
    let mut at = a.to_string();
    while let Some(g) = model
        .actors
        .iter()
        .find(|x| x.id == at)
        .and_then(|x| x.general.clone())
    {
        if out.contains(&g) {
            break;
        }
        out.push(g.clone());
        at = g;
    }
    out
}

/// The rights of the model, or none when it declares no actors.
pub(crate) fn rights(
    model: &Model,
    s: &Schema,
    settings: &Firestore,
) -> Result<Option<Rights>, CartridgeError> {
    if model.actors.is_empty() && model.rights.is_empty() {
        return Ok(None);
    }
    let refuse = |reason: &str| unsupported(&model.name, reason);
    if !settings.roles.is_empty() {
        return Err(refuse(
            "the model declares its actors and rights: remove `[firestore.roles]` from the profile",
        ));
    }
    if settings.clients == FirestoreClients::Read {
        return Err(refuse(
            "clients cannot read under rules while rights are held through documents (memberships): keep `clients = \"none\"` and read through the store",
        ));
    }
    let mut out = Rights {
        holders: BTreeMap::new(),
        specific: BTreeMap::new(),
        rights: BTreeMap::new(),
        queries: BTreeMap::new(),
    };
    for a in &model.actors {
        let mut hs = Vec::new();
        for h in &a.holders {
            hs.push(holder(model, s, h).map_err(|r| unsupported(&a.id, r))?);
        }
        out.holders.insert(a.id.clone(), hs);
        for g in generals(model, &a.id) {
            out.specific.entry(g).or_default().insert(a.id.clone());
        }
    }
    let held_on = |actor: &str, class: &str| {
        out.specific.get(actor).is_some_and(|xs| {
            xs.iter().any(|x| {
                out.holders[x]
                    .iter()
                    .any(|h| h.cls.as_deref() == Some(class))
            })
        })
    };
    // Held by the caller's credentials, or by every caller.
    let everywhere = |actor: &str| {
        out.specific.get(actor).is_some_and(|xs| {
            xs.iter().any(|x| {
                let holders = &out.holders[x];
                holders.is_empty() || holders.iter().any(|h| h.cls.is_none())
            })
        })
    };
    let mut rights: BTreeMap<(String, String), Vec<ClassRight>> = BTreeMap::new();
    let mut queries: BTreeMap<String, Vec<QueryRight>> = BTreeMap::new();
    // Where a right looks from the documents of a collection: there or on one
    // they are in, the nearest first.
    let reach = |actor: &str, end: Option<&String>, ci: usize| {
        let above = std::iter::successors(Some(ci), |&c| s.collections[c].parent);
        let mut above = above.map(|c| &s.collections[c]).enumerate();
        let (on, via, up) = match end {
            Some(end) => above.find_map(|(up, c)| {
                let f = c.fields.iter().find(|f| &f.id == end)?;
                Some((f.value.target.clone()?, Some(f.value.name.clone()), up))
            })?,
            None => {
                let (up, c) = above.find(|(_, c)| held_on(actor, &c.class))?;
                (c.class.clone(), None, up)
            }
        };
        Some(ClassRight {
            actor: actor.to_string(),
            on: Some(on),
            via,
            up,
        })
    };
    let nowhere = |r: &qed_model::ir::Right, about: &str| {
        // The gate's S.Right refuses it; so does this, whatever gate ran: a
        // right nobody can have is a mistake.
        unsupported(
            &r.id,
            format!(
                "{} is held neither on {about}, nor on an object it is in, nor everywhere: say where (`of its …`)",
                r.actor
            ),
        )
    };
    for r in &model.rights {
        if let Some(q) = &r.query {
            let Some(i) = model.queries.iter().position(|x| &x.id == q) else {
                continue;
            };
            let q = &model.queries[i];
            let query = &s.queries[i];
            let asked = q
                .context
                .iter()
                .map(|c| (s.collections[query.owner].var.clone(), c));
            let params = q.params.iter().filter_map(|p| match &p.r#type {
                TypeRef::ClassTypeRef { target } => Some((py_name(&p.name), target)),
                _ => None,
            });
            let objects: Vec<(String, ClassRight)> = asked
                .chain(params)
                .filter_map(|(name, class)| {
                    let place = reach(&r.actor, r.owner_end.as_ref(), s.find(class)?)?;
                    Some((name, place))
                })
                .collect();
            if objects.is_empty() && (r.owner_end.is_some() || !everywhere(&r.actor)) {
                return Err(nowhere(r, "what the query is asked about"));
            }
            queries
                .entry(s.queries[i].name.clone())
                .or_default()
                .push(QueryRight {
                    actor: r.actor.clone(),
                    objects,
                    caller: r.caller.as_deref().map(py_name),
                });
            continue;
        }
        let Some(class) = &r.class else { continue };
        let Some(ci) = s.find(class) else {
            return Err(unsupported(&r.id, format!("{class} is not stored")));
        };
        let place = match reach(&r.actor, r.owner_end.as_ref(), ci) {
            Some(place) => place,
            None if r.owner_end.is_none() && everywhere(&r.actor) => ClassRight {
                actor: r.actor.clone(),
                on: None,
                via: None,
                up: 0,
            },
            None => return Err(nowhere(r, &format!("a {class}"))),
        };
        for action in &r.actions {
            if !["create", "read", "change", "delete"].contains(&action.as_str()) {
                return Err(unsupported(
                    &r.id,
                    format!("the event `{action}`: Firestore stores have no state machines"),
                ));
            }
            rights
                .entry((class.clone(), action.clone()))
                .or_default()
                .push(place.clone());
        }
    }
    out.rights = rights;
    out.queries = queries;
    Ok(Some(out))
}

/// Who holds an actor, as the store reads it: a field of the class's
/// documents, or of the documents of one of its subcollections whose
/// fields equal literals.
fn holder(model: &Model, s: &Schema, h: &qed_model::ir::Holder) -> Result<Holder, String> {
    let field = |id: &str| py_name(last(id));
    let Some(class) = &h.class else {
        return Ok(Holder {
            cls: None,
            user: None,
            parts: None,
            values: Vec::new(),
        });
    };
    let user = h.user.as_deref().map(field);
    let Some(list) = &h.list else {
        return Ok(Holder {
            cls: Some(class.clone()),
            user,
            parts: None,
            values: Vec::new(),
        });
    };
    let owner = s.find(class).ok_or("its class is not stored")?;
    let element = model
        .classes
        .iter()
        .flat_map(|c| &c.attrs)
        .find(|a| &a.id == list)
        .and_then(|a| match &a.r#type {
            TypeRef::ClassTypeRef { target } => Some(target.clone()),
            _ => None,
        })
        .ok_or("its list holds no objects")?;
    let parts = s.collections[owner]
        .parts
        .iter()
        .map(|&p| &s.collections[p])
        .find(|c| c.class == element)
        .ok_or("the objects of its list are not a subcollection")?
        .name
        .clone();
    let mut values = Vec::new();
    if let Some(c) = &h.condition {
        let mut all = Vec::new();
        crate::queries::conjuncts(c, &mut all);
        for e in all {
            values.push(equality(model, h.element.as_deref(), e).ok_or(
                "its condition is not a conjunction of values of the element equal to literals (`the role of the member is equal to Editor`)",
            )?);
        }
    }
    Ok(Holder {
        cls: Some(class.clone()),
        user,
        parts: Some(parts),
        values,
    })
}

/// `the role of the member is equal to Editor`: the field and the literal.
fn equality(model: &Model, element: Option<&str>, e: &Expr) -> Option<(String, String)> {
    let Expr::Binary {
        op: BinaryOp::Eq,
        lhs,
        rhs,
    } = e
    else {
        return None;
    };
    let side = |a: &Expr, b: &Expr| {
        let Expr::Member { attr, object } = a else {
            return None;
        };
        let Expr::ParamRef { name } = object.as_ref() else {
            return None;
        };
        if Some(name.as_str()) != element {
            return None;
        }
        let value = crate::literal(model, b, None)?;
        Some((py_name(last(attr)), value))
    };
    side(lhs, rhs).or_else(|| side(rhs, lhs))
}

/// The classes and tables `access.py` gains: who holds each actor, the
/// actors that have each one's rights, and the rights.
pub(crate) fn access(r: &Rights) -> String {
    let mut out = String::from(ACCESS_CLASSES);
    out.push_str(
        "# Per actor of the model: who holds it; none: the callers whose credentials\n\
         # (the tenant's roles) name it.\n\
         HOLDERS: dict[str, tuple[Holder, ...]] = {\n",
    );
    for (actor, hs) in &r.holders {
        let items = hs
            .iter()
            .map(|h| {
                let mut args = vec![layout::keyword("cls", opt(&h.cls))];
                if let Some(u) = &h.user {
                    args.push(layout::keyword("user", lit(u)));
                }
                if let Some(p) = &h.parts {
                    args.push(layout::keyword("parts", lit(p)));
                }
                if !h.values.is_empty() {
                    let pairs = h
                        .values
                        .iter()
                        .map(|(f, v)| layout::tuple(vec![lit(f).into(), v.clone().into()]))
                        .collect();
                    args.push(layout::keyword("values", layout::tuple(pairs)));
                }
                layout::call("Holder", args)
            })
            .collect();
        let head = format!("{}: ", lit(actor));
        out.push_str(&layout::lines(&layout::tuple(items), "    ", &head, ","));
    }
    close(&mut out, r.holders.is_empty());
    out.push_str(
        "# Per actor: the actors that have its rights, itself and those that are a kind\n\
         # of it.\n\
         SPECIFIC: dict[str, frozenset[str]] = {\n",
    );
    for (actor, xs) in &r.specific {
        let set = layout::set(xs.iter().map(|x| Py::from(lit(x))).collect());
        let head = format!("{}: ", lit(actor));
        out.push_str(&layout::lines(
            &layout::call("frozenset", vec![set]),
            "    ",
            &head,
            ",",
        ));
    }
    close(&mut out, r.specific.is_empty());
    out.push_str(
        "# Per class and action (create, read, change, delete): who may.\n\
         RIGHTS: dict[tuple[str, str], tuple[Right, ...]] = {\n",
    );
    for ((class, action), rs) in &r.rights {
        let items = rs.iter().map(right).collect();
        let head = format!("({}, {}): ", lit(class), lit(action));
        out.push_str(&layout::lines(&layout::tuple(items), "    ", &head, ","));
    }
    close(&mut out, r.rights.is_empty());
    out.push_str(
        "# Per query: who may ask it.\n\
         QUERY_RIGHTS: dict[str, tuple[QueryRight, ...]] = {\n",
    );
    for (query, rs) in &r.queries {
        let items = rs
            .iter()
            .map(|x| {
                let mut args = vec![lit(&x.actor).into()];
                if !x.objects.is_empty() {
                    let pairs = x
                        .objects
                        .iter()
                        .map(|(p, place)| layout::tuple(vec![lit(p).into(), right(place)]))
                        .collect();
                    args.push(layout::keyword("objects", layout::tuple(pairs)));
                }
                if let Some(c) = &x.caller {
                    args.push(layout::keyword("caller", lit(c)));
                }
                layout::call("QueryRight", args)
            })
            .collect();
        let head = format!("{}: ", lit(query));
        out.push_str(&layout::lines(&layout::tuple(items), "    ", &head, ","));
    }
    close(&mut out, r.queries.is_empty());
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

/// `Right("Viewer", on="Team", via="team", up=1)`.
fn right(x: &ClassRight) -> Py {
    let mut args = vec![lit(&x.actor).into()];
    if let Some(on) = &x.on {
        args.push(layout::keyword("on", lit(on)));
    }
    if let Some(via) = &x.via {
        args.push(layout::keyword("via", lit(via)));
    }
    if x.up > 0 {
        args.push(layout::keyword("up", x.up.to_string()));
    }
    layout::call("Right", args)
}

/// The last part of an id (`Member.user` is `user`).
fn last(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

fn opt(v: &Option<String>) -> String {
    v.as_deref().map_or_else(|| "None".to_string(), lit)
}

/// Closes a table: `{}` when it is empty.
fn close(out: &mut String, empty: bool) {
    if empty {
        out.truncate(out.len() - 2);
        out.push_str("{}\n\n");
    } else {
        out.push_str("}\n\n");
    }
}

const ACCESS_CLASSES: &str = r#"

class Server:
    """The server itself as a caller, acting on its own: nothing is checked for it.
    Give `SERVER` on purpose; a missing identity is never taken for it."""


SERVER = Server()

# Who makes a call: the identity authentication gave, or the server.
Caller = str | Server


def identify(caller: Caller) -> str | None:
    """The caller's identity, None for the server; DeniedError when it is missing
    (None, an empty text), as for a user who is not signed in."""
    if isinstance(caller, Server):
        return None
    if not isinstance(caller, str) or not caller:
        raise DeniedError("a call names its caller")
    return caller


@dataclass(frozen=True)
class Holder:
    """Who holds an actor: on the documents of `cls` (None: every caller), the
    caller named by their field `user`, or by the field `user` of a document of
    their subcollection `parts` whose fields have the `values`."""

    cls: str | None
    user: str | None = None
    parts: str | None = None
    values: tuple[tuple[str, Any], ...] = ()


@dataclass(frozen=True)
class Right:
    """A right of an actor, held on the documents of `on` (None: everywhere):
    the document itself, or the one its reference field `via` leads to; `up`
    counts the documents to go up first, 1 for the parent."""

    actor: str
    on: str | None = None
    via: str | None = None
    up: int = 0


@dataclass(frozen=True)
class QueryRight:
    """A right to ask a query, held where its `objects` say: each names a document
    the query is asked about, and the right the caller needs there; the parameter
    `caller` is the caller's identity."""

    actor: str
    objects: tuple[tuple[str, Right], ...] = ()
    caller: str | None = None


def moves(cls: str, changed: Mapping[str, Any]) -> bool:
    """Whether changing these values of a document may change who holds a right on
    it: the reference a right goes through, or the text that names a holder."""
    rights = RIGHTS.get((cls, "change"), ())
    if any(r.via in changed for r in rights if r.via is not None and r.up == 0):
        return True
    return any(name in changed for name in holder_names(cls))


def holder_names(cls: str) -> set[str]:
    """The texts of a document that name who holds an actor on it (the author of a
    comment, the user of a space)."""
    holders = [h for hs in HOLDERS.values() for h in hs if h.cls == cls]
    return {h.user for h in holders if h.user is not None and h.parts is None}


"#;

/// Whether the store checks the model's rights.
pub(crate) fn on(s: &Schema) -> bool {
    s.rights.is_some()
}

/// The module's helpers that read who holds an actor, in Firestore.
pub(crate) fn helpers() -> String {
    let mut out = def(
        "",
        "_scope",
        &[
            "client: Any".into(),
            "tx: Any".into(),
            "right: access.Right".into(),
            "path: str".into(),
            "docs: dict[str, Mapping[str, Any]]".into(),
        ],
        "tuple[str, str] | None",
    );
    out.push_str(SCOPE_BODY);
    out.push_str(&def(
        "",
        "_source",
        &[
            "right: access.Right".into(),
            "path: str".into(),
            "data: Mapping[str, Any]".into(),
        ],
        "str | None",
    ));
    out.push_str(SOURCE_BODY);
    out.push_str(&def(
        "",
        "_holds",
        &[
            "client: Any".into(),
            "tx: Any".into(),
            "caller: str".into(),
            "roles: frozenset[str] | None".into(),
            "actors: frozenset[str]".into(),
            "where: tuple[str, str] | None".into(),
            "data: Mapping[str, Any] | None = None".into(),
        ],
        "bool",
    ));
    out.push_str(HOLDS_BODY);
    out.push_str(&def(
        "",
        "_allowed",
        &[
            "client: Any".into(),
            "tx: Any".into(),
            "caller: str".into(),
            "roles: frozenset[str] | None".into(),
            "cls: str".into(),
            "action: str".into(),
            "path: str".into(),
            "data: Mapping[str, Any]".into(),
        ],
        "bool",
    ));
    out.push_str(ALLOWED_BODY);
    out
}

const SCOPE_BODY: &str = r#"    """The document on which a right's actor is held, its class and path; None when
    held everywhere, or when the field leading to it is empty. `docs` are the
    values of the documents read so far, by path."""
    if right.on is None:
        return None
    at = path.rsplit("/", 2 * right.up)[0]
    if right.via is None:
        return (right.on, at)
    if at not in docs:
        docs[at] = client.document(at).get(transaction=tx).to_dict() or {}
    target = docs[at].get(right.via)
    return None if target is None else (right.on, str(target))


"#;

const SOURCE_BODY: &str = r#"    """What tells whether a right holds on the document at `path`: the reference it
    follows from there, or the document it looks at. Documents of a list with the
    same sources have the same answer, read once."""
    if right.on is None:
        return None
    if right.via is not None and right.up == 0:
        return str(data.get(right.via))
    return path.rsplit("/", 2 * right.up)[0]


"#;

const HOLDS_BODY: &str = r#"    """Whether the caller holds one of `actors`: by their credentials (`roles`), as
    every caller, or on the document `where` (its class and path; `data`, its
    values when they are known)."""
    for actor in sorted(actors):
        holders = access.HOLDERS.get(actor, ())
        if not holders and roles is not None and actor in roles:
            return True
        for h in holders:
            if h.cls is None:
                return True
            if where is None or h.cls != where[0] or h.user is None:
                continue
            if h.parts is None:
                if data is None:
                    data = client.document(where[1]).get(transaction=tx).to_dict()
                if (data or {}).get(h.user) == caller:
                    return True
                continue
            query = client.collection(f"{where[1]}/{h.parts}")
            query = query.where(filter=FieldFilter(h.user, "==", caller))
            for field, value in h.values:
                query = query.where(filter=FieldFilter(field, "==", value))
            if list(query.limit(1).get(transaction=tx)):
                return True
    return False


"#;

const ALLOWED_BODY: &str = r#"    """Whether a right of the action on the class lets the caller do it on the
    document at `path`, whose values are `data`."""
    docs = {path: data}
    for right in access.RIGHTS.get((cls, action), ()):
        where = _scope(client, tx, right, path, docs)
        known = docs.get(where[1]) if where is not None else None
        actors = access.SPECIFIC[right.actor]
        if _holds(client, tx, caller, roles, actors, where, known):
            return True
    return False


"#;

/// The store's methods that check the caller: `roles`, `allow`, `readable`
/// and `ask`. `given` is what the context function is called with.
pub(crate) fn store_methods(given: &str) -> String {
    let mut out = String::new();
    out.push_str(&def(
        "    ",
        "roles",
        &["self".into(), "cls: str".into(), "action: str".into()],
        "frozenset[str] | None",
    ));
    let _ = write!(
        out,
        "        \"\"\"The actors the caller's credentials name (the tenant's roles).\"\"\"\n\
         \x20       action = \"read\" if action == \"read\" else \"write\"\n\
         \x20       given = {given}\n\
         \x20       return access.resolve(given, self._database).roles\n\n"
    );
    out.push_str(&def(
        "    ",
        "allow",
        &[
            "self".into(),
            "client: Any".into(),
            "tx: Any".into(),
            "caller: access.Caller".into(),
            "cls: str".into(),
            "action: str".into(),
            "path: str".into(),
            "data: Mapping[str, Any]".into(),
        ],
        "None",
    ));
    out.push_str(ALLOW_BODY);
    out.push_str(&def(
        "    ",
        "readable",
        &[
            "self".into(),
            "client: Any".into(),
            "caller: access.Caller".into(),
            "cls: str".into(),
            "snaps: Iterable[Any]".into(),
        ],
        "list[Any]",
    ));
    out.push_str(READABLE_BODY);
    out.push_str(&def(
        "    ",
        "ask",
        &[
            "self".into(),
            "caller: access.Caller".into(),
            "cls: str".into(),
            "query: str".into(),
            "given: Mapping[str, Any]".into(),
        ],
        "None",
    ));
    out.push_str(ASK_BODY);
    out
}

const ALLOW_BODY: &str = r#"        """Raise DeniedError unless the caller may do the action on the document at
        `path`; the server may."""
        who = access.identify(caller)
        if who is None:
            return
        roles = self.roles(cls, action)
        if not _allowed(client, tx, who, roles, cls, action, path, data):
            raise DeniedError(f"the caller may not {action} this {cls}")

    def allow_names(
        self, caller: access.Caller, cls: str, data: Mapping[str, Any]
    ) -> None:
        """Raise DeniedError when the caller writes someone else's name where a
        document says who holds an actor on it: whatever right lets them write, they
        write in their own name."""
        who = access.identify(caller)
        given = [data.get(name) for name in access.holder_names(cls)]
        if who is not None and any(name not in (None, who) for name in given):
            raise DeniedError(f"the caller writes a {cls} in their own name only")

    def allow_copies(
        self,
        client: Any,
        tx: Any,
        caller: access.Caller,
        shape: Shape,
        data: Mapping[str, Any],
    ) -> None:
        """Raise DeniedError unless the caller may read the documents whose values
        `data` copies: a copy shows them."""
        for reference, cls in sorted({(c.reference, c.source) for c in shape.copies}):
            path = data.get(reference)
            if path is not None and access.identify(caller) is not None:
                source = _require(client, tx, path)
                self.allow(client, tx, caller, cls, "read", path, source)

"#;

const READABLE_BODY: &str = r#"        """The documents the caller may read, in their order: whether the caller holds
        an actor on a document is read once per document."""
        who = access.identify(caller)
        if who is None:
            return list(snaps)
        roles = self.roles(cls, "read")
        seen: dict[tuple[Any, ...], bool] = {}
        out = []
        for snap in snaps:
            path, data = snap.reference.path, snap.to_dict() or {}
            rights = access.RIGHTS.get((cls, "read"), ())
            key = tuple(_source(r, path, data) for r in rights)
            if key not in seen:
                args = (client, None, who, roles, cls, "read", path, data)
                seen[key] = _allowed(*args)
            if seen[key]:
                out.append(snap)
        return out

"#;

const ASK_BODY: &str = r#"        """Raise DeniedError unless the caller may ask the query with the parameters
        `given`; the server may."""
        who = access.identify(caller)
        if who is None:
            return
        client = self.client(cls, "read")
        roles = self.roles(cls, "read")
        for right in access.QUERY_RIGHTS.get(query, ()):
            if right.caller is not None and given[right.caller] != who:
                continue
            actors = access.SPECIFIC[right.actor]
            docs: dict[str, Mapping[str, Any]] = {}
            places = [
                _scope(client, None, r, str(given[name]), docs)
                for name, r in right.objects
            ]
            if all(
                _holds(client, None, who, roles, actors, w) for w in places or [None]
            ):
                return
        raise DeniedError(f"the caller may not ask {query}")

"#;

/// The `*, caller` parameters of a repository method, after `params`.
pub(crate) fn with_caller(s: &Schema, mut params: Vec<String>) -> Vec<String> {
    if on(s) {
        if !params.iter().any(|p| p == "*") {
            params.push("*".into());
        }
        let star = params.iter().position(|p| p == "*").expect("a star");
        params.insert(star + 1, "caller: access.Caller".into());
    }
    params
}

/// The arguments of a store call, with the caller when rights are checked.
pub(crate) fn args(s: &Schema, mut args: Vec<String>) -> Vec<String> {
    if on(s) {
        args.push("caller".into());
    }
    args
}

/// The fixed methods of the store as they read with rights checked: each
/// takes the caller and checks it inside its transaction.
pub(crate) fn checked(methods: &str) -> String {
    let edits: [(&str, String); 13] = [
        ("        access.authorize(tenant, cls, action)\n", String::new()),
        (
            "    def create_document(\n        self, shape: Shape, cls: type[T], parent: str | None, value: T\n    ) -> Read[T]:\n",
            def(
                "    ",
                "create_document",
                &[
                    "self".into(),
                    "shape: Shape".into(),
                    "cls: type[T]".into(),
                    "parent: str | None".into(),
                    "value: T".into(),
                    "caller: access.Caller".into(),
                ],
                "Read[T]",
            ),
        ),
        (
            "            if parent is not None:\n                _require(client, tx, parent)\n            _fill(client, tx, shape, data)\n",
            "            self.allow(client, tx, caller, shape.name, \"create\", ref.path, data)\n            self.allow_names(caller, shape.name, data)\n            if parent is not None:\n                _require(client, tx, parent)\n            _fill(client, tx, shape, data)\n            self.allow_copies(client, tx, caller, shape, data)\n".into(),
        ),
        (
            "    def get_document(self, shape: Shape, cls: type[T], path: str) -> Read[T] | None:\n        \"\"\"The document at `path`, or None.\"\"\"\n        snap = self.client(shape.name, \"read\").document(path).get()\n        return _wrap(shape, cls, snap) if snap.exists else None\n",
            def(
                "    ",
                "get_document",
                &[
                    "self".into(),
                    "shape: Shape".into(),
                    "cls: type[T]".into(),
                    "path: str".into(),
                    "caller: access.Caller".into(),
                ],
                "Read[T] | None",
            ) + "        \"\"\"The document at `path`, or None; DeniedError if the caller may not\n        read it.\"\"\"\n        access.identify(caller)\n        client = self.client(shape.name, \"read\")\n        snap = client.document(path).get()\n        if not snap.exists:\n            return None\n        data = snap.to_dict() or {}\n        self.allow(client, None, caller, shape.name, \"read\", path, data)\n        return _wrap(shape, cls, snap)\n",
        ),
        (
            "    def list_documents(\n        self, shape: Shape, cls: type[T], parent: str | None\n    ) -> list[Read[T]]:\n        \"\"\"Every document of a collection, by key.\"\"\"\n",
            def(
                "    ",
                "list_documents",
                &[
                    "self".into(),
                    "shape: Shape".into(),
                    "cls: type[T]".into(),
                    "parent: str | None".into(),
                    "caller: access.Caller".into(),
                ],
                "list[Read[T]]",
            ) + "        \"\"\"Every document of a collection that the caller may read, by key.\"\"\"\n",
        ),
        (
            "        return [_wrap(shape, cls, snap) for snap in query.stream()]\n\n    def update_document(",
            "        snaps = self.readable(client, caller, shape.name, query.stream())\n        return [_wrap(shape, cls, snap) for snap in snaps]\n\n    def update_document(".into(),
        ),
        (
            "        given: Mapping[str, Any],\n        token: Any,\n    ) -> Read[T]:\n",
            "        given: Mapping[str, Any],\n        token: Any,\n        caller: access.Caller,\n    ) -> Read[T]:\n".into(),
        ),
        (
            "            contract.check_token(shape, token, _token(shape, snap))\n            contract.check_owners(shape, {**(snap.to_dict() or {}), **data})\n",
            "            stored = snap.to_dict() or {}\n            self.allow(client, tx, caller, shape.name, \"change\", path, stored)\n            if access.moves(shape.name, data):\n                merged = {**stored, **data}\n                self.allow(client, tx, caller, shape.name, \"change\", path, merged)\n            self.allow_names(caller, shape.name, data)\n            contract.check_token(shape, token, _token(shape, snap))\n            contract.check_owners(shape, {**stored, **data})\n".into(),
        ),
        (
            "            _fill(client, tx, shape, data)\n            copies = _dependents(",
            "            _fill(client, tx, shape, data)\n            self.allow_copies(client, tx, caller, shape, data)\n            copies = _dependents(".into(),
        ),
        (
            "        data = contract.changes(shape, given)\n",
            "        access.identify(caller)\n        data = contract.changes(shape, given)\n".into(),
        ),
        (
            "`token` (when given) was read.\"\"\"\n",
            "`token` (when given) was read.\"\"\"\n        access.identify(caller)\n".into(),
        ),
        (
            "    def delete_document(self, shape: Shape, path: str, token: Any) -> bool:\n",
            def(
                "    ",
                "delete_document",
                &[
                    "self".into(),
                    "shape: Shape".into(),
                    "path: str".into(),
                    "token: Any".into(),
                    "caller: access.Caller".into(),
                ],
                "bool",
            ),
        ),
        (
            "            if not snap.exists:\n                return False\n",
            "            if not snap.exists:\n                return False\n            stored = snap.to_dict() or {}\n            self.allow(client, tx, caller, shape.name, \"delete\", path, stored)\n".into(),
        ),
    ];
    let mut out = methods.to_string();
    for (from, to) in edits {
        assert_eq!(
            out.matches(from).count(),
            1,
            "the store's methods changed: {from}"
        );
        out = out.replacen(from, &to, 1);
    }
    out
}

/// The answers of a repository's own query, those the caller may read when
/// rights are checked: the clause of the comprehension that wraps them.
pub(crate) fn stream(s: &Schema, cls: &str, out: &mut String) -> &'static str {
    if !on(s) {
        return "snap in query.stream()";
    }
    let call = layout::call(
        "self._store.readable",
        vec![
            "client".into(),
            "caller".into(),
            lit(cls).into(),
            "query.stream()".into(),
        ],
    );
    out.push_str(&layout::statement("        ", "snaps = ", &call));
    "snap in snaps"
}

/// `self._store.ask(caller, …)`: a query is asked only by a caller one of
/// its rights lets.
pub(crate) fn ask(s: &Schema, q: &crate::queries::Query, out: &mut String) {
    if !on(s) {
        return;
    }
    let mut pairs: Vec<String> = q
        .params
        .iter()
        .map(|p| format!("{}: {}", lit(&p.name), p.name))
        .collect();
    // The document the query is for, by its path.
    if q.scope == crate::queries::Scope::Parent {
        pairs.insert(0, format!("{}: parent", lit(&s.collections[q.owner].var)));
    }
    let call = layout::call(
        "self._store.ask",
        vec![
            "caller".into(),
            lit(&s.collections[q.target].class).into(),
            lit(&q.name).into(),
            format!("{{{}}}", pairs.join(", ")).into(),
        ],
    );
    out.push_str(&layout::statement("        ", "", &call));
}
