//! Actors and their rights (roadmap step 36): `An Owner is an actor and a
//! kind of Editor, held by:` and `An Editor may change a Project of its
//! team.` Names are resolved here; that each actor can be held where its
//! rights apply, and that no actor is a kind of itself, is the gate's
//! (S.Actor, S.Holder, S.Right in `lean/Qed/Gate/Actors.lean`).

use super::*;
use crate::ir::{Actor, Holder, Right};
use syntax::{ActorDecl, HolderDecl, RightDecl};

/// The actions every class has; any other is an event of its state machine.
pub const ACTIONS: [&str; 4] = ["create", "read", "change", "delete"];

impl Resolver {
    /// The actors and rights of the document, after its classes, state
    /// machines, associations and queries.
    pub(super) fn actors(&self, model: &mut Model, doc: &Document) {
        let names: Vec<String> = doc
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Actor(a) => Some(a.name.text.clone()),
                _ => None,
            })
            .collect();
        for d in &doc.decls {
            if let Decl::Actor(a) = d
                && let Some(actor) = self.actor(model, &names, a)
            {
                if model.actors.iter().any(|o| o.id == actor.id) {
                    self.note(Error::at(
                        a.name.pos,
                        format!("actor {} is already declared", a.name.text),
                    ));
                } else {
                    model.actors.push(actor);
                }
            }
        }
        for d in &doc.decls {
            if let Decl::Right(r) = d
                && let Some(right) = self.right(model, &names, r)
            {
                if model.rights.iter().any(|o| o.id == right.id) {
                    self.note(Error::at(
                        r.actor.pos,
                        format!(
                            "{} already has a right on the same {}: join the actions in one sentence",
                            r.actor.text,
                            if r.query.is_some() { "query and end" } else { "class and end" }
                        ),
                    ));
                } else {
                    model.rights.push(right);
                }
            }
        }
    }

    fn actor_named(&self, names: &[String], id: &Ident) -> Option<String> {
        if names.contains(&id.text) {
            return Some(id.text.clone());
        }
        self.note(
            Error::at(id.pos, format!("unknown actor {}", id.text)).about(&id.text, names.to_vec()),
        );
        None
    }

    fn actor(&self, model: &Model, names: &[String], a: &ActorDecl) -> Option<Actor> {
        if self.names.contains(&a.name.text) {
            self.note(Error::at(
                a.name.pos,
                format!(
                    "{} already names a class, an enumeration or a format: give the actor another name",
                    a.name.text
                ),
            ));
            return None;
        }
        let general = match &a.general {
            Some(g) => Some(self.actor_named(names, g)?),
            None => None,
        };
        let holders = a
            .holders
            .iter()
            .map(|h| self.holder(model, h))
            .collect::<Option<Vec<_>>>()?;
        Some(Actor {
            id: a.name.text.clone(),
            name: a.name.text.clone(),
            general,
            holders,
            description: a.description.clone(),
        })
    }

    /// `every caller`, `the user of a PersonalSpace`, `the user of each
    /// member of the members of a Team such that …`.
    fn holder(&self, model: &Model, h: &HolderDecl) -> Option<Holder> {
        let mut out = Holder {
            class: None,
            list: None,
            element: None,
            user: None,
            condition: None,
        };
        let (Some(attribute), Some(class)) = (&h.attribute, &h.class) else {
            return Some(out);
        };
        let ci = self.ok(self.class_index(class))?;
        out.class = Some(class.text.clone());
        let n = self.ok(self.name(attribute))?;
        let (Some(element), Some(list)) = (&h.element, &h.list) else {
            out.user = Some(self.single(model, ci, &n, attribute)?);
            return Some(out);
        };
        let scope = Scope {
            model,
            class: Some(ci),
            params: &[],
            post: false,
            bound: None,
        };
        let attr = self.ok(self.list_attr(&scope, list))?;
        let TypeRef::ClassTypeRef { target } = &attr.r#type else {
            self.note(Error::at(
                list.pos,
                format!(
                    "the {} of a {} are values: the callers are named by objects of a list",
                    list.words.join(" "),
                    class.text
                ),
            ));
            return None;
        };
        let ei = self.ok(self.class_index(&Ident {
            text: target.clone(),
            pos: list.pos,
        }))?;
        out.user = Some(self.single(model, ei, &n, attribute)?);
        let v = self.ok(self.name(element))?;
        out.list = Some(attr.id.clone());
        out.element = Some(v.clone());
        if let Some(c) = &h.condition {
            let params = [Parameter {
                default_length: false,
                named_kind: None,
                sensitivity: None,
                minimum_length: None,
                fewest: None,
                format: None,
                decimals: None,
                unit: None,
                name: v,
                r#type: attr.r#type.clone(),
                range: None,
                length: None,
                capacity: None,
            }];
            let scope = Scope {
                model,
                class: Some(ci),
                params: &params,
                post: false,
                bound: None,
            };
            out.condition = Some(self.ok(self.expr(&scope, c))?);
        }
        Some(out)
    }

    /// A single text attribute of the class `ci`, by name: the caller's
    /// identity.
    fn single(&self, model: &Model, ci: usize, n: &str, at: &Name) -> Option<String> {
        let text = crate::ir::TypeRef::PrimTypeRef {
            prim: crate::ir::PrimType::String,
        };
        match self.find_attr(model, Some(ci), n) {
            Some(a) if a.multiplicity.upper == Some(1) && a.r#type == text => Some(a.id.clone()),
            _ => {
                let class = &model.classes[ci].name;
                self.note(
                    Error::at(
                        at.pos,
                        format!(
                            "{class} has no single text attribute \"{}\": a caller is named by a text",
                            at.words.join(" ")
                        ),
                    )
                    .about(at.words.join(" "), self.attr_names(model, Some(ci), false)),
                );
                None
            }
        }
    }

    fn right(&self, model: &Model, names: &[String], r: &RightDecl) -> Option<Right> {
        let actor = self.actor_named(names, &r.actor)?;
        let mut out = Right {
            id: String::new(),
            actor: actor.clone(),
            actions: Vec::new(),
            class: None,
            owner_end: None,
            query: None,
            caller: None,
            description: r.description.clone(),
        };
        if let Some(q) = &r.query {
            let n = self.ok(self.name(q))?;
            let Some(query) = model.queries.iter().find(|x| x.name == n) else {
                let known: Vec<String> = model.queries.iter().map(|x| words(&x.name)).collect();
                self.note(
                    Error::at(q.pos, format!("unknown query \"{}\"", q.words.join(" ")))
                        .about(q.words.join(" "), known),
                );
                return None;
            };
            if let Some(p) = &r.caller {
                let n = self.ok(self.name(p))?;
                if !query.params.iter().any(|x| x.name == n) {
                    let known: Vec<String> = query.params.iter().map(|x| words(&x.name)).collect();
                    self.note(
                        Error::at(
                            p.pos,
                            format!(
                                "the query \"{}\" has no parameter \"{}\"",
                                q.words.join(" "),
                                p.words.join(" ")
                            ),
                        )
                        .about(p.words.join(" "), known),
                    );
                    return None;
                }
                out.caller = Some(n);
            }
            out.id = format!("right.{actor}.{}", query.id);
            if let Some(end) = &r.owner_end {
                // An end of an object the query is asked about: the one it is
                // for (`for a Project`), or one it takes.
                let about: Vec<&str> = query_objects(query).collect();
                let id = self.ok(self.owner_end(model, &about, end))?;
                out.id = format!("{}.{}", out.id, crate::tuml::names::last_segment(&id));
                out.owner_end = Some(id);
            }
            out.query = Some(query.id.clone());
            return Some(out);
        }
        let class = r.class.as_ref()?;
        let ci = self.ok(self.class_index(class))?;
        let events: Vec<String> = model.classes[ci]
            .statemachine
            .iter()
            .flat_map(|m| m.transitions.iter().map(|t| t.event.name.clone()))
            .collect();
        for a in &r.actions {
            let n = self.ok(self.name(a))?;
            if !ACTIONS.contains(&n.as_str()) && !events.contains(&n) {
                let mut known: Vec<String> = ACTIONS.iter().map(|x| x.to_string()).collect();
                known.extend(events.iter().map(|e| words(e)));
                known.dedup();
                self.note(
                    Error::at(
                        a.pos,
                        format!(
                            "\"{}\" is neither create, read, change nor delete, nor an event of a {}",
                            a.words.join(" "),
                            class.text
                        ),
                    )
                    .about(a.words.join(" "), known),
                );
                return None;
            }
            if out.actions.contains(&n) {
                self.note(Error::at(
                    a.pos,
                    format!("\"{}\" is named twice", a.words.join(" ")),
                ));
                return None;
            }
            out.actions.push(n);
        }
        out.id = format!("right.{actor}.{}", class.text);
        if let Some(end) = &r.owner_end {
            let id = self.ok(self.owner_end(model, &[&class.text], end))?;
            out.id = format!("{}.{}", out.id, crate::tuml::names::last_segment(&id));
            out.owner_end = Some(id);
        }
        out.class = Some(class.text.clone());
        Some(out)
    }

    /// `of its team`: the end, away from the class, of an association of
    /// two ends one of which is at the class; for a part, at the nearest of
    /// its wholes that has one of this name (`a Revision of its team`, the
    /// team of the project the revision is in).
    fn owner_end(&self, model: &Model, about: &[&str], end: &Name) -> Result<String, Error> {
        let n = self.name(end)?;
        let mut known: Vec<String> = Vec::new();
        for at in with_wholes(model, about) {
            let far = model.associations.iter().filter_map(|a| match &a.ends[..] {
                [x, y] if y.participant == at => Some(x),
                [x, y] if x.participant == at => Some(y),
                _ => None,
            });
            let far: Vec<&AssociationEnd> = far.collect();
            if let Some(e) = far.iter().find(|e| e.name == n || e.synonyms.contains(&n)) {
                return Ok(e.id.clone());
            }
            known.extend(far.iter().map(|e| words(&e.name)));
        }
        Err(Error::at(
            end.pos,
            format!(
                "\"{}\" is not the far end of an association of a {1}, nor of an object a {1} is a part of",
                end.words.join(" "),
                if about.is_empty() { "query without an object".to_string() } else { about.join(" or ") }
            ),
        )
        .about(end.words.join(" "), known))
    }
}

/// The classes of the objects a query is asked about: the one it is for, and
/// those of its parameters.
fn query_objects(q: &crate::ir::Query) -> impl Iterator<Item = &str> {
    let params = q.params.iter().filter_map(|p| match &p.r#type {
        TypeRef::ClassTypeRef { target } => Some(target.as_str()),
        _ => None,
    });
    q.context.as_deref().into_iter().chain(params)
}

/// The classes and those their objects are parts of, directly or through
/// others, nearest first.
fn with_wholes<'a>(model: &'a Model, classes: &[&'a str]) -> Vec<&'a str> {
    let mut out = classes.to_vec();
    let mut next = 0;
    while let Some(&part) = out.get(next) {
        for w in &model.classes {
            let holds = w.attrs.iter().any(|a| {
                a.kind == crate::ir::AttrKind::Value
                    && matches!(&a.r#type, TypeRef::ClassTypeRef { target } if target == part)
            });
            if holds && !out.contains(&w.id.as_str()) {
                out.push(&w.id);
            }
        }
        next += 1;
    }
    out
}
