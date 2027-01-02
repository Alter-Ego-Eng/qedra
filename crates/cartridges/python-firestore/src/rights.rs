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

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::bounded::unsupported;
use qed_mda::firestore::{Firestore, FirestoreClients};
use qed_model::documentstore as d;
use qed_model::documentstore::{Constant, DocumentStore};
use qed_model::ir::{BinaryOp, Expr, Model, TypeRef};

use crate::py_name;

/// Who holds an actor (`access.Holder`).
pub(crate) struct Holder {
    /// The class on whose documents it is held; none: every caller.
    pub cls: Option<String>,
    pub user: Option<String>,
    /// The subcollection whose documents name the callers.
    pub parts: Option<String>,
    /// Fields and what they equal.
    pub values: Vec<(String, Constant)>,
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
    /// Per class: the fields that hold the caller who created the document.
    pub creators: BTreeMap<String, Vec<String>>,
}

/// `- author: text …, the caller who creates it`: per class of documents,
/// the fields.
fn creators(
    model: &Model,
    s: &DocumentStore,
) -> Result<BTreeMap<String, Vec<String>>, CartridgeError> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for a in model.classes.iter().flat_map(|c| &c.attrs) {
        if !a.creator {
            continue;
        }
        let mut held = false;
        for c in &s.collections {
            if let Some(f) = field(c, &a.id) {
                held = true;
                out.entry(c.id.clone())
                    .or_default()
                    .push(f.contract.name.clone());
            }
        }
        if !held {
            return Err(unsupported(
                &a.id,
                "only a document says who created it, not an object inside one",
            ));
        }
    }
    Ok(out)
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
    s: &DocumentStore,
    settings: &Firestore,
) -> Result<Option<d::StoreRights>, CartridgeError> {
    let creators = creators(model, s)?;
    if model.actors.is_empty() && model.rights.is_empty() {
        // Without them no method knows its caller.
        return match creators.first_key_value() {
            Some((class, fields)) => Err(unsupported(
                &format!("{class}.{}", fields[0]),
                "a store knows who creates an object only when the model says who may do what: declare its actors and rights",
            )),
            None => Ok(None),
        };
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
        creators,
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
        let above =
            std::iter::successors(Some(ci), |&c| find(s, s.collections[c].parent.as_ref()?));
        let mut above = above.map(|c| &s.collections[c]).enumerate();
        let (on, via, up) = match end {
            Some(end) => above.find_map(|(up, c)| {
                let f = &field(c, end)?.contract;
                Some((f.holds.clone()?, Some(f.name.clone()), up))
            })?,
            None => {
                let (up, c) = above.find(|(_, c)| held_on(actor, &c.id))?;
                (c.id.clone(), None, up)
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
                .filter_map(|c| Some((s.collections[find(s, &query.owner)?].variable.clone(), c)));
            let params = q.params.iter().filter_map(|p| match &p.r#type {
                TypeRef::ClassTypeRef { target } => Some((py_name(&p.name), target)),
                _ => None,
            });
            let objects: Vec<(String, ClassRight)> = asked
                .chain(params)
                .filter_map(|(name, class)| {
                    let place = reach(&r.actor, r.owner_end.as_ref(), find(s, class)?)?;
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
        let Some(ci) = find(s, class) else {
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
    Ok(Some(stated(&out)))
}

/// Who holds an actor, as the store reads it: a field of the class's
/// documents, or of the documents of one of its subcollections whose
/// fields equal literals.
fn holder(model: &Model, s: &DocumentStore, h: &qed_model::ir::Holder) -> Result<Holder, String> {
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
    let owner = find(s, class).ok_or("its class is not stored")?;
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
        .find(|p| **p == element)
        .and_then(|p| find(s, p))
        .map(|i| &s.collections[i])
        .ok_or("the objects of its list are not a subcollection")?
        .collection
        .clone();
    let mut values = Vec::new();
    if let Some(c) = &h.condition {
        let mut all = Vec::new();
        conjuncts(c, &mut all);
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
fn equality(model: &Model, element: Option<&str>, e: &Expr) -> Option<(String, Constant)> {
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
        let value = literal(model, b)?;
        Some((py_name(last(attr)), value))
    };
    side(lhs, rhs).or_else(|| side(rhs, lhs))
}

/// The last part of an id (`Member.user` is `user`).
fn last(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// A right, and where it is held.
fn right(r: &ClassRight) -> d::StoreRight {
    d::StoreRight {
        actor: r.actor.clone(),
        source: r.on.clone(),
        via: r.via.clone(),
        up: r.up as i64,
    }
}

/// The rights as the store's metamodel has them.
fn stated(r: &Rights) -> d::StoreRights {
    let holder = |h: &Holder| d::StoreHolder {
        source: h.cls.clone(),
        user: h.user.clone(),
        parts: h.parts.clone(),
        values: h
            .values
            .iter()
            .map(|(field, value)| d::HolderValue {
                field: field.clone(),
                value: value.clone(),
            })
            .collect(),
    };
    d::StoreRights {
        holders: r
            .holders
            .iter()
            .map(|(actor, hs)| d::ActorHolders {
                actor: actor.clone(),
                holders: hs.iter().map(holder).collect(),
            })
            .collect(),
        generals: r
            .specific
            .iter()
            .map(|(actor, kinds)| d::ActorKinds {
                actor: actor.clone(),
                kinds: kinds.iter().cloned().collect(),
            })
            .collect(),
        rights: r
            .rights
            .iter()
            .map(|((class, action), rs)| d::ActionRights {
                target: class.clone(),
                action: action.clone(),
                rights: rs.iter().map(right).collect(),
            })
            .collect(),
        queries: r
            .queries
            .iter()
            .map(|(query, rs)| d::QueryRights {
                query: query.clone(),
                rights: rs
                    .iter()
                    .map(|x| d::AskedRight {
                        actor: x.actor.clone(),
                        objects: x
                            .objects
                            .iter()
                            .map(|(p, place)| d::AskedObject {
                                parameter: p.clone(),
                                right: right(place),
                            })
                            .collect(),
                        caller: x.caller.clone(),
                    })
                    .collect(),
            })
            .collect(),
        creators: r
            .creators
            .iter()
            .map(|(class, fields)| d::CreatorFields {
                source: class.clone(),
                fields: fields.clone(),
            })
            .collect(),
    }
}

/// Where the collection of a class is among a store's.
fn find(store: &DocumentStore, class: &str) -> Option<usize> {
    store.collections.iter().position(|c| c.id == class)
}

/// The field of an attribute or an end.
fn field<'s>(c: &'s d::Collection, element: &str) -> Option<&'s d::StoredField> {
    c.fields.iter().find(|f| f.contract.element == element)
}

/// The conditions that an `and` joins.
fn conjuncts<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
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

/// The value of a literal of the model.
fn literal(model: &Model, e: &Expr) -> Option<Constant> {
    let (kind, text) = match e {
        Expr::BoolLit { value } => (d::ConstantKind::Truth, value.to_string()),
        Expr::IntLit { value } => (d::ConstantKind::Number, value.to_string()),
        Expr::DecimalLit { value } => (d::ConstantKind::Number, value.to_string()),
        Expr::StringLit { value } => (d::ConstantKind::Text, value.clone()),
        Expr::EnumLit { literal } => {
            let mut literals = model.enums.iter().flat_map(|e| &e.literals);
            let named = literals.find(|l| &l.id == literal)?;
            (d::ConstantKind::Text, named.name.clone())
        }
        Expr::Unary {
            op: qed_model::ir::UnaryOp::Neg,
            operand,
        } => {
            let c = literal(model, operand)?;
            (c.kind, format!("-{}", c.text))
        }
        _ => return None,
    };
    Some(Constant { kind, text })
}
