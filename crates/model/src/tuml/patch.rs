//! Patches: apply `Add`, `Replace` and `Remove` operations to a model's syntax
//! tree. The result is resolved again as a whole, so a patch can never leave a
//! dangling reference unnoticed; the Lean gate then checks the meaning.
//!
//! Deterministic: added declarations go after the existing ones, merged
//! attributes, values, states and transitions go after the existing ones of
//! the same element, and replaced declarations keep their place.

use super::Error;
use super::lexer::Pos;
use super::names::{camel, move_words, trigger_words};
use super::syntax::{
    self, Decl, Document, Ident, MachineItem, Name, Op, Patch, StateDecl, TraceItem, TypeItem,
};

mod instances;
mod kinds;
mod other_names;
mod preferences;
mod roles;

pub(super) use kinds::{belongs_to, kind, position, top_name, written_as};
use kinds::{code_decl_for, same_code};
pub(super) use other_names::canonical as own_names;

pub fn apply(doc: Document, patch: &Patch) -> Result<Document, Error> {
    let (doc, mut errors) = apply_all(doc, patch);
    if errors.is_empty() {
        Ok(doc)
    } else {
        Err(errors.remove(0))
    }
}

/// Apply every operation that applies, and return the problems of the
/// others (each is skipped), in the patch's order.
pub fn apply_all(mut doc: Document, patch: &Patch) -> (Document, Vec<Error>) {
    if patch.model.text != doc.name.text {
        let e = Error::at(
            patch.model.pos,
            format!(
                "this patch is for model {}, but the model is {}",
                patch.model.text, doc.name.text
            ),
        );
        return (doc, vec![e]);
    }
    if patch.version != doc.version {
        let e = Error::at(
            patch.model.pos,
            format!(
                "this patch is for version {} of {}, but the model is at version {}",
                patch.version, doc.name.text, doc.version
            ),
        );
        return (doc, vec![e]);
    }
    if let Some(d) = &patch.description {
        doc.description = Some(d.clone());
    }
    // Names the patch targets by another name read as the element's own
    // (step 37a).
    let patch = &other_names::canonical(&doc, patch);
    let mut errors = Vec::new();
    let mut note = |r: Result<(), Error>| {
        if let Err(e) = r {
            errors.push(e);
        }
    };
    for op in &patch.ops {
        match op {
            Op::Add(decls) => {
                for d in decls {
                    note(add(&mut doc, d));
                }
            }
            Op::Replace(decls) => {
                for d in decls {
                    note(replace(&mut doc, d));
                }
            }
            Op::Change(decls) => {
                for d in decls {
                    if let Decl::Instance(i) = d {
                        note(instances::change(&mut doc, i));
                    }
                }
            }
            Op::RemoveFromInstance { instance, slots } => {
                note(instances::remove_slots(&mut doc, instance, slots));
            }
            Op::RemoveElement(name) => note(remove_element(&mut doc, name)),
            Op::RemoveOperation(name) => match find_operation(&doc, name) {
                Some(i) => {
                    doc.decls.remove(i);
                }
                None => note(Err(no_operation(&doc, name))),
            },
            Op::RemoveQuery(name) => match find_query(&doc, name) {
                Some(i) => {
                    doc.decls.remove(i);
                }
                None => note(Err(no_query(&doc, name))),
            },
            Op::RemoveRequirement(name, pos) => match find_requirement(&doc, name) {
                Some(i) => {
                    doc.decls.remove(i);
                }
                None => note(Err(no_requirement(&doc, name, *pos))),
            },
            Op::RemoveFromType { ty, items } => {
                for item in items {
                    note(remove_from_type(&mut doc, ty, item));
                }
            }
            Op::RemoveFromMachine {
                machine,
                context,
                items,
            } => match find_machine(&doc, machine, context) {
                Ok(idx) => {
                    for item in items {
                        note(remove_from_machine(&mut doc.decls[idx], item));
                    }
                }
                Err(e) => note(Err(e)),
            },
            Op::Use(names) => {
                for n in names {
                    if n.text == doc.name.text {
                        note(Err(Error::at(n.pos, "a model does not use itself")));
                    } else if doc.uses.iter().any(|u| u.text == n.text) {
                        note(Err(Error::at(
                            n.pos,
                            format!("{} already uses {}", doc.name.text, n.text),
                        )));
                    } else {
                        doc.uses.push(n.clone());
                    }
                }
            }
            // What the patch was written against changes nothing.
            Op::Original(_) => {}
            Op::Move { names, .. } => note(Err(Error::at(
                names[0].pos,
                "a Move changes two models: give it in a patch of its own to `qed apply`",
            ))),
        }
    }
    (doc, errors)
}

fn words(name: &Name) -> String {
    name.words.join(" ")
}

fn list(items: impl IntoIterator<Item = String>) -> String {
    let v: Vec<String> = items.into_iter().collect();
    if v.is_empty() {
        "none".into()
    } else {
        v.join(", ")
    }
}

fn find_operation(doc: &Document, op: &Name) -> Option<usize> {
    doc.decls
        .iter()
        .position(|d| matches!(d, Decl::Operation { name, .. } if name.words == op.words))
}

fn no_operation(doc: &Document, op: &Name) -> Error {
    let names = doc.decls.iter().filter_map(|d| match d {
        Decl::Operation { name, .. } => Some(words(name)),
        _ => None,
    });
    Error::at(
        op.pos,
        format!(
            "there is no operation \"{}\" (operations: {})",
            words(op),
            list(names)
        ),
    )
}

fn find_query(doc: &Document, q: &Name) -> Option<usize> {
    doc.decls
        .iter()
        .position(|d| matches!(d, Decl::Query(x) if x.name.words == q.words))
}

fn no_query(doc: &Document, q: &Name) -> Error {
    let names = doc.decls.iter().filter_map(|d| match d {
        Decl::Query(x) => Some(words(&x.name)),
        _ => None,
    });
    Error::at(
        q.pos,
        format!(
            "there is no query \"{}\" (queries: {})",
            words(q),
            list(names)
        ),
    )
}

fn find_requirement(doc: &Document, name: &str) -> Option<usize> {
    doc.decls
        .iter()
        .position(|d| matches!(d, Decl::Requirement(x) if x.name == name))
}

fn no_requirement(doc: &Document, name: &str, pos: Pos) -> Error {
    let names = doc.decls.iter().filter_map(|d| match d {
        Decl::Requirement(x) => Some(format!("\"{}\"", x.name)),
        _ => None,
    });
    Error::at(
        pos,
        format!(
            "there is no requirement \"{name}\" (requirements: {})",
            list(names)
        ),
    )
}

fn find_top(doc: &Document, name: &str) -> Option<usize> {
    doc.decls.iter().position(|d| top_name(d) == Some(name))
}

fn find_derived(doc: &Document, derived: &Name, context: &str) -> Option<usize> {
    doc.decls.iter().position(|d| {
        matches!(d, Decl::Derived { name, context: c, .. } if name.words == derived.words && c.text == context)
    })
}

fn find_rule(doc: &Document, rule: &str, context: &str) -> Option<usize> {
    doc.decls.iter().position(
        |d| matches!(d, Decl::Rule { name, context: c, .. } if name == rule && c.text == context),
    )
}

fn find_machine_of(doc: &Document, context: &str) -> Option<usize> {
    doc.decls
        .iter()
        .position(|d| matches!(d, Decl::StateMachine { context: c, .. } if c.text == context))
}

fn find_machine(doc: &Document, machine: &Ident, context: &Ident) -> Result<usize, Error> {
    match find_machine_of(doc, &context.text) {
        Some(i) => match &doc.decls[i] {
            Decl::StateMachine { name, .. } if name.text == machine.text => Ok(i),
            Decl::StateMachine { name, .. } => Err(Error::at(
                machine.pos,
                format!(
                    "the state machine of {} is {}, not {}",
                    context.text, name.text, machine.text
                ),
            )),
            _ => unreachable!(),
        },
        None => Err(Error::at(
            context.pos,
            format!("{} has no state machine", context.text),
        )),
    }
}

fn add(doc: &mut Document, d: &Decl) -> Result<(), Error> {
    // Making an element defined in code precise: the declaration takes its place.
    if let Some(i) = code_decl_for(doc, d) {
        doc.decls[i] = d.clone();
        return Ok(());
    }
    match d {
        Decl::Instance(new) => instances::add(doc, new, d)?,
        Decl::Preference(_) => preferences::add(doc, d)?,
        Decl::Actor(_) | Decl::Right(_) => roles::add(doc, d)?,
        Decl::TextMaximum { pos, .. } => {
            if doc.decls.iter().any(|e| kind(e) == kind(d)) {
                return Err(Error::at(
                    *pos,
                    "the model states the most characters of a text; use \"Replace:\" to change it",
                ));
            }
            doc.decls.push(d.clone());
        }
        Decl::Format { name, .. } => match find_top(doc, &name.text) {
            None => doc.decls.push(d.clone()),
            Some(i) => return Err(already(name, &doc.decls[i])),
        },
        Decl::Code { name, pos, .. } => {
            if doc.decls.iter().any(|e| same_code(e, d)) {
                return Err(Error::at(
                    *pos,
                    format!("\"{name}\" is already defined in code"),
                ));
            }
            doc.decls.push(d.clone());
        }
        Decl::Enum {
            name,
            literals,
            description,
        } => match find_top(doc, &name.text) {
            None => doc.decls.push(d.clone()),
            Some(i) => {
                let Decl::Enum {
                    literals: old,
                    description: old_description,
                    ..
                } = &mut doc.decls[i]
                else {
                    return Err(already(name, &doc.decls[i]));
                };
                describe(old_description, description, name)?;
                for l in literals {
                    if old.iter().any(|o| o.name.text == l.name.text) {
                        return Err(Error::at(
                            l.name.pos,
                            format!("{} is already a value of {}", l.name.text, name.text),
                        ));
                    }
                    old.push(l.clone());
                }
            }
        },
        Decl::Class {
            name,
            synonyms,
            is_abstract,
            superclass,
            attrs,
            description,
            owners,
        } => match find_top(doc, &name.text) {
            None => doc.decls.push(d.clone()),
            Some(i) => {
                let Decl::Class {
                    synonyms: old_synonyms,
                    is_abstract: old_abstract,
                    superclass: old_super,
                    attrs: old,
                    description: old_description,
                    owners: old_owners,
                    ..
                } = &mut doc.decls[i]
                else {
                    return Err(already(name, &doc.decls[i]));
                };
                // Other names added to a class (step 37a).
                for s in synonyms {
                    if !old_synonyms.iter().any(|o| o.text == s.text) {
                        old_synonyms.push(s.clone());
                    }
                }
                describe(old_description, description, name)?;
                let same_super =
                    superclass.as_ref().map(|s| &s.text) == old_super.as_ref().map(|s| &s.text);
                let kind_given = *is_abstract || superclass.is_some();
                if kind_given && (*is_abstract != *old_abstract || !same_super) {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "{} already exists with another kind; use \"Replace:\" to change what it is a kind of",
                            name.text
                        ),
                    ));
                }
                // `belongs to a Floor or a Wall`: owners given to a class
                // that has none, or the same ones again (an abstract class
                // or a kind is refused by the gate, S.Owners).
                if !owners.is_empty() {
                    let names = |o: &[Ident]| o.iter().map(|i| i.text.clone()).collect::<Vec<_>>();
                    if !old_owners.is_empty() && names(old_owners) != names(owners) {
                        return Err(Error::at(
                            name.pos,
                            format!(
                                "{} already belongs to other owners; use \"Replace:\" to change them",
                                name.text
                            ),
                        ));
                    }
                    *old_owners = owners.clone();
                }
                for a in attrs {
                    if old
                        .iter()
                        .any(|o| camel(&o.name.words) == camel(&a.name.words))
                    {
                        return Err(Error::at(
                            a.name.pos,
                            format!(
                                "{} already has \"{}\"; use \"Replace:\" to change it",
                                name.text,
                                words(&a.name)
                            ),
                        ));
                    }
                    old.push(a.clone());
                }
            }
        },
        Decl::Rule {
            name,
            name_pos,
            context,
            ..
        } => {
            if find_rule(doc, name, &context.text).is_some() {
                return Err(Error::at(
                    *name_pos,
                    format!(
                        "rule \"{name}\" already exists for {}; use \"Replace:\" to change it",
                        context.text
                    ),
                ));
            }
            doc.decls.push(d.clone());
        }
        Decl::Derived { name, context, .. } => {
            if find_derived(doc, name, &context.text).is_some() {
                return Err(Error::at(
                    name.pos,
                    format!(
                        "the {} of {} already exists; use \"Replace:\" to change it",
                        name.words.join(" "),
                        context.text
                    ),
                ));
            }
            doc.decls.push(d.clone());
        }
        Decl::StateMachine {
            name,
            context,
            states,
            actions,
            transitions,
            description,
        } => match find_machine_of(doc, &context.text) {
            None => {
                if !own_states(states) {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "{} has no state machine yet: a new state machine needs a \"- states:\" line",
                            context.text
                        ),
                    ));
                }
                doc.decls.push(d.clone());
            }
            Some(i) => {
                let Decl::StateMachine {
                    name: old_name,
                    states: old_states,
                    actions: old_actions,
                    transitions: old_transitions,
                    description: old_description,
                    ..
                } = &mut doc.decls[i]
                else {
                    unreachable!()
                };
                if old_name.text == name.text {
                    describe(old_description, description, name)?;
                }
                if old_name.text != name.text {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "{} already has the state machine {}; add to it under that name",
                            context.text, old_name.text
                        ),
                    ));
                }
                for s in states {
                    if old_states.iter().any(|o| o.name.text == s.name.text) {
                        return Err(Error::at(
                            s.name.pos,
                            format!("{} is already a state of {}", s.name.text, name.text),
                        ));
                    }
                    let around = |s: &StateDecl| s.container.as_ref().map(|c| c.text.clone());
                    if s.initial
                        && old_states
                            .iter()
                            .any(|o| o.initial && around(o) == around(s))
                    {
                        return Err(Error::at(
                            s.name.pos,
                            format!(
                                "{} already has an initial state; use \"Replace:\" to change it",
                                around(s).unwrap_or_else(|| name.text.clone())
                            ),
                        ));
                    }
                    old_states.push(s.clone());
                }
                for a in actions {
                    if old_actions.iter().any(|o| o.words() == a.words()) {
                        return Err(Error::at(
                            a.pos,
                            format!(
                                "\"{}\" already says what is done; remove it first (\"Remove from state machine {} for …\") to change it",
                                a.words(),
                                name.text
                            ),
                        ));
                    }
                    old_actions.push(a.clone());
                }
                for t in transitions {
                    let key = (
                        camel(&t.event.words),
                        t.way(),
                        &t.source.text,
                        &t.target.text,
                    );
                    if old_transitions.iter().any(|o| {
                        (
                            camel(&o.event.words),
                            o.way(),
                            &o.source.text,
                            &o.target.text,
                        ) == key
                    }) {
                        return Err(Error::at(
                            t.pos,
                            format!(
                                "\"{}, {}\" already exists; use \"Replace:\" to change it",
                                trigger_words(&camel(&t.event.words), t.way()),
                                move_words(&t.source.text, &t.target.text, t.way())
                            ),
                        ));
                    }
                    old_transitions.push(t.clone());
                }
            }
        },
        Decl::Association { name, .. } => {
            if let Some(i) = find_top(doc, &name.text) {
                return Err(already(name, &doc.decls[i]));
            }
            doc.decls.push(d.clone());
        }
        Decl::Operation { name, .. } => {
            if find_operation(doc, name).is_some() {
                return Err(Error::at(
                    name.pos,
                    format!(
                        "operation \"{}\" already exists; use \"Replace:\" or choose another name",
                        words(name)
                    ),
                ));
            }
            doc.decls.push(d.clone());
        }
        Decl::Requirement(r) => match find_requirement(doc, &r.name) {
            // `Add:` on an existing requirement adds what it refines and
            // the elements that meet it.
            Some(i) => {
                let Decl::Requirement(old) = &mut doc.decls[i] else {
                    unreachable!("found a requirement")
                };
                match (&old.context, &r.context) {
                    (_, None) => {}
                    (None, Some(c)) if old.items.is_empty() => old.context = Some(c.clone()),
                    (Some(a), Some(b)) if a.text == b.text => {}
                    _ => {
                        return Err(Error::at(
                            r.name_pos,
                            format!(
                                "requirement \"{}\" is for another class; use \"Replace:\" to change it",
                                r.name
                            ),
                        ));
                    }
                }
                for p in &r.refines {
                    if !old.refines.iter().any(|o| o.0 == p.0) {
                        old.refines.push(p.clone());
                    }
                }
                for item in &r.items {
                    if !old.items.iter().any(|o| same_item(o, item)) {
                        old.items.push(item.clone());
                    }
                }
                let ident = Ident {
                    text: format!("requirement \"{}\"", r.name),
                    pos: r.name_pos,
                };
                describe(&mut old.description, &r.description, &ident)?;
            }
            None => doc.decls.push(d.clone()),
        },
        Decl::Query(q) => {
            if find_query(doc, &q.name).is_some() {
                return Err(Error::at(
                    q.name.pos,
                    format!(
                        "query \"{}\" already exists; use \"Replace:\" or choose another name",
                        words(&q.name)
                    ),
                ));
            }
            doc.decls.push(d.clone());
        }
    }
    Ok(())
}

/// `Add:` on an existing element may give it a description it does not have yet.
fn describe(old: &mut Option<String>, new: &Option<String>, name: &Ident) -> Result<(), Error> {
    match (old.as_ref(), new) {
        (_, None) => Ok(()),
        (None, Some(text)) => {
            *old = Some(text.clone());
            Ok(())
        }
        (Some(_), Some(_)) => Err(Error::at(
            name.pos,
            format!(
                "{} already has a description; use \"Replace:\" to change it",
                name.text
            ),
        )),
    }
}

fn already(name: &Ident, existing: &Decl) -> Error {
    Error::at(
        name.pos,
        format!(
            "{} already exists as {}; use \"Replace:\" or choose another name",
            name.text,
            kind(existing)
        ),
    )
}

fn replace(doc: &mut Document, d: &Decl) -> Result<(), Error> {
    if let Decl::Operation { name, .. } = d {
        let i = find_operation(doc, name).ok_or_else(|| no_operation(doc, name))?;
        doc.decls[i] = d.clone();
        return Ok(());
    }
    if let Decl::Query(q) = d {
        let i = find_query(doc, &q.name).ok_or_else(|| no_query(doc, &q.name))?;
        doc.decls[i] = d.clone();
        return Ok(());
    }
    if let Decl::Requirement(r) = d {
        let i = find_requirement(doc, &r.name)
            .ok_or_else(|| no_requirement(doc, &r.name, r.name_pos))?;
        doc.decls[i] = d.clone();
        return Ok(());
    }
    match d {
        Decl::Preference(_) => return preferences::replace(doc, d),
        Decl::Actor(_) | Decl::Right(_) => return roles::replace(doc, d),
        _ => {}
    }
    let (found, pos, what) = match d {
        Decl::Preference(_) | Decl::Actor(_) | Decl::Right(_) => unreachable!("replaced above"),
        Decl::Instance(i) => (
            instances::find(doc, &i.name.text),
            i.name.pos,
            format!("instance {}", i.name.text),
        ),
        Decl::TextMaximum { pos, .. } => (
            doc.decls.iter().position(|e| kind(e) == kind(d)),
            *pos,
            kind(d).to_string(),
        ),
        Decl::Code { name, pos, .. } => (
            doc.decls.iter().position(|e| same_code(e, d)),
            *pos,
            format!("\"{name}\" defined in code"),
        ),
        Decl::Enum { name, .. }
        | Decl::Class { name, .. }
        | Decl::Association { name, .. }
        | Decl::Format { name, .. } => (
            find_top(doc, &name.text)
                .filter(|&i| std::mem::discriminant(&doc.decls[i]) == std::mem::discriminant(d)),
            name.pos,
            format!(
                "{} {}",
                kind(d).split_once(' ').map_or("", |k| k.1),
                name.text
            ),
        ),
        Decl::Rule {
            name,
            name_pos,
            context,
            ..
        } => (
            find_rule(doc, name, &context.text),
            *name_pos,
            format!("rule \"{name}\" for {}", context.text),
        ),
        Decl::Derived { name, context, .. } => (
            find_derived(doc, name, &context.text),
            name.pos,
            format!("the {} of {}", name.words.join(" "), context.text),
        ),
        Decl::StateMachine {
            name,
            context,
            states,
            ..
        } => {
            if !own_states(states) {
                return Err(Error::at(
                    name.pos,
                    "a replacing state machine needs its \"- states:\" line",
                ));
            }
            (
                find_machine_of(doc, &context.text),
                name.pos,
                format!("state machine for {}", context.text),
            )
        }
        Decl::Operation { .. } | Decl::Query(_) | Decl::Requirement(_) => {
            unreachable!("replaced above")
        }
    };
    match found {
        Some(i) => {
            if let Decl::Class { name, attrs, .. } = d
                && attrs.is_empty()
                && let Decl::Class { attrs: old, .. } = &doc.decls[i]
                && !old.is_empty()
            {
                // `An X is a kind of Y.` replaces the kind and keeps no attributes:
                // say so, since dropping every attribute is rarely intended.
                return Err(Error::at(
                    name.pos,
                    format!(
                        "this would remove every attribute of {}; list the attributes, or remove them explicitly",
                        name.text
                    ),
                ));
            }
            doc.decls[i] = d.clone();
            Ok(())
        }
        None => Err(Error::at(
            pos,
            format!("there is no {what} to replace; use \"Add:\""),
        )),
    }
}

fn remove_element(doc: &mut Document, name: &Ident) -> Result<(), Error> {
    if find_top(doc, &name.text).is_none()
        && let Some(i) = instances::find(doc, &name.text)
    {
        doc.decls.remove(i);
        return Ok(());
    }
    let Some(i) = find_top(doc, &name.text) else {
        let names = doc.decls.iter().filter_map(top_name).map(str::to_string);
        return Err(Error::at(
            name.pos,
            format!(
                "there is no class, enumeration or association {}; there are: {}",
                name.text,
                list(names)
            ),
        ));
    };
    let is_class = matches!(doc.decls[i], Decl::Class { .. });
    doc.decls.remove(i);
    roles::removed(doc, &name.text);
    if is_class {
        // Rules, the state machine and the queries of the class belong to it.
        doc.decls.retain(|d| !belongs_to(d, &name.text));
    }
    Ok(())
}

fn remove_from_type(doc: &mut Document, ty: &Ident, item: &TypeItem) -> Result<(), Error> {
    if let TypeItem::Preference(name, pos) = item {
        return preferences::remove(doc, ty, name, *pos);
    }
    let Some(i) = find_top(doc, &ty.text) else {
        return Err(Error::at(
            ty.pos,
            format!("there is no class or enumeration {}", ty.text),
        ));
    };
    match (item, &mut doc.decls[i]) {
        (TypeItem::Attribute(a), Decl::Class { attrs, .. }) => {
            let key = camel(&a.words);
            let Some(k) = attrs.iter().position(|o| camel(&o.name.words) == key) else {
                let names = attrs.iter().map(|o| words(&o.name));
                return Err(Error::at(
                    a.pos,
                    format!(
                        "{} has no attribute \"{}\"; its attributes are: {}",
                        ty.text,
                        words(a),
                        list(names)
                    ),
                ));
            };
            attrs.remove(k);
        }
        (TypeItem::Literal(l), Decl::Enum { literals, .. }) => {
            let Some(k) = literals.iter().position(|o| o.name.text == l.text) else {
                let names = literals.iter().map(|o| o.name.text.clone());
                return Err(Error::at(
                    l.pos,
                    format!(
                        "{} is not a value of {}; its values are: {}",
                        l.text,
                        ty.text,
                        list(names)
                    ),
                ));
            };
            literals.remove(k);
        }
        (TypeItem::Rule(r, pos), Decl::Class { .. }) => {
            let Some(k) = find_rule(doc, r, &ty.text) else {
                let names = doc.decls.iter().filter_map(|d| match d {
                    Decl::Rule { name, context, .. } if context.text == ty.text => {
                        Some(format!("\"{name}\""))
                    }
                    _ => None,
                });
                return Err(Error::at(
                    *pos,
                    format!(
                        "{} has no rule \"{r}\"; its rules are: {}",
                        ty.text,
                        list(names)
                    ),
                ));
            };
            doc.decls.remove(k);
        }
        (TypeItem::Derived(n), Decl::Class { .. }) => {
            let Some(k) = find_derived(doc, n, &ty.text) else {
                let names = doc.decls.iter().filter_map(|d| match d {
                    Decl::Derived { name, context, .. } if context.text == ty.text => {
                        Some(format!("the {}", name.words.join(" ")))
                    }
                    _ => None,
                });
                return Err(Error::at(
                    n.pos,
                    format!(
                        "{} has no derived value \"{}\"; its derived values are: {}",
                        ty.text,
                        n.words.join(" "),
                        list(names)
                    ),
                ));
            };
            doc.decls.remove(k);
        }
        (TypeItem::StateMachine(m), Decl::Class { .. }) => {
            let k = find_machine(doc, m, ty)?;
            doc.decls.remove(k);
        }
        (TypeItem::Literal(l), Decl::Class { .. }) => {
            return Err(Error::at(
                l.pos,
                format!(
                    "{} is a class: write an attribute name, \"Rule\" \"name\" or \"State machine\" Name",
                    ty.text
                ),
            ));
        }
        (item, _) => {
            let pos = match item {
                TypeItem::Attribute(n) | TypeItem::Derived(n) => n.pos,
                TypeItem::Rule(_, p) | TypeItem::Preference(_, p) => *p,
                TypeItem::Literal(i) | TypeItem::StateMachine(i) => i.pos,
            };
            return Err(Error::at(
                pos,
                format!(
                    "{} is an enumeration: list the values to remove, such as \"- EUR\"",
                    ty.text
                ),
            ));
        }
    }
    Ok(())
}

fn remove_from_machine(decl: &mut Decl, item: &MachineItem) -> Result<(), Error> {
    let Decl::StateMachine {
        name,
        states,
        actions,
        transitions,
        ..
    } = decl
    else {
        unreachable!()
    };
    match item {
        MachineItem::State(s) => {
            let Some(k) = states.iter().position(|o| o.name.text == s.text) else {
                let names = states.iter().map(|o| o.name.text.clone());
                return Err(not_found_state(s, &name.text, names));
            };
            states.remove(k);
            // The states inside it go with it, and so do theirs. Neither
            // transitions nor what a state does can exist without the state.
            let mut gone = vec![s.text.clone()];
            let mut i = 0;
            while let Some(around) = gone.get(i).cloned() {
                i += 1;
                states.retain(|o| {
                    let inside = o.container.as_ref().is_some_and(|c| c.text == around);
                    if inside {
                        gone.push(o.name.text.clone());
                    }
                    !inside
                });
            }
            transitions
                .retain(|t| !gone.contains(&t.source.text) && !gone.contains(&t.target.text));
            actions.retain(|a| !gone.contains(&a.state.text));
        }
        MachineItem::Action { leaving, state } => {
            let wanted = syntax::action_words(*leaving, &state.text);
            let Some(k) = actions.iter().position(|a| a.words() == wanted) else {
                let names = actions.iter().map(|a| format!("\"{}\"", a.words()));
                return Err(Error::at(
                    state.pos,
                    format!(
                        "{} says nothing for \"{wanted}\"; it says what is done for: {}",
                        name.text,
                        list(names)
                    ),
                ));
            };
            actions.remove(k);
        }
        MachineItem::Transition {
            event,
            way,
            source,
            target,
            pos,
        } => {
            let key = (camel(&event.words), *way, &source.text, &target.text);
            let Some(k) = transitions.iter().position(|o| {
                (
                    camel(&o.event.words),
                    o.way(),
                    &o.source.text,
                    &o.target.text,
                ) == key
            }) else {
                let names = transitions.iter().map(|o| {
                    format!(
                        "\"{}, {}\"",
                        trigger_words(&camel(&o.event.words), o.way()),
                        move_words(&o.source.text, &o.target.text, o.way())
                    )
                });
                return Err(Error::at(
                    *pos,
                    format!(
                        "{} has no transition \"{}, {}\"; its transitions are: {}",
                        name.text,
                        trigger_words(&camel(&event.words), *way),
                        move_words(&source.text, &target.text, *way),
                        list(names)
                    ),
                ));
            };
            transitions.remove(k);
        }
    }
    Ok(())
}

/// Whether the states of the machine itself are given, not only some inside
/// others.
fn own_states(states: &[StateDecl]) -> bool {
    states.iter().any(|s| s.container.is_none())
}

fn not_found_state(s: &Ident, machine: &str, names: impl Iterator<Item = String>) -> Error {
    Error::at(
        s.pos,
        format!(
            "{} is not a state of {machine}; its states are: {}",
            s.text,
            list(names)
        ),
    )
}

/// Two items naming the same element, wherever they were written.
fn same_item(a: &TraceItem, b: &TraceItem) -> bool {
    match (a, b) {
        (TraceItem::Element(x), TraceItem::Element(y))
        | (TraceItem::StateMachine(x), TraceItem::StateMachine(y))
        | (TraceItem::State(x), TraceItem::State(y)) => x.text == y.text,
        (TraceItem::Attribute(x), TraceItem::Attribute(y))
        | (TraceItem::Operation(x), TraceItem::Operation(y))
        | (TraceItem::Query(x), TraceItem::Query(y)) => x.words == y.words,
        (TraceItem::Rule(x, _), TraceItem::Rule(y, _)) => x == y,
        (
            TraceItem::Transition {
                event: e1,
                source: s1,
                target: t1,
                ..
            },
            TraceItem::Transition {
                event: e2,
                source: s2,
                target: t2,
                ..
            },
        ) => e1.words == e2.words && s1.text == s2.text && t1.text == t2.text,
        _ => false,
    }
}
