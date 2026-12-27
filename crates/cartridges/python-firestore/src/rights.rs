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
use qed_model::documentstore::Constant;
use qed_model::ir::{BinaryOp, Expr, Model, TypeRef};

use crate::{Schema, py_name};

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
fn creators(model: &Model, s: &Schema) -> Result<BTreeMap<String, Vec<String>>, CartridgeError> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for a in model.classes.iter().flat_map(|c| &c.attrs) {
        if !a.creator {
            continue;
        }
        let mut held = false;
        for c in &s.collections {
            if let Some(f) = c.fields.iter().find(|f| f.id == a.id) {
                held = true;
                out.entry(c.class.clone())
                    .or_default()
                    .push(f.value.name.clone());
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
    s: &Schema,
    settings: &Firestore,
) -> Result<Option<Rights>, CartridgeError> {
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
        let value = crate::marks::literal(model, b, None)?;
        Some((py_name(last(attr)), value))
    };
    side(lhs, rhs).or_else(|| side(rhs, lhs))
}

/// The last part of an id (`Member.user` is `user`).
fn last(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}
