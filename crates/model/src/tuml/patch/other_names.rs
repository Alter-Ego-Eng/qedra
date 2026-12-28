//! Patches that name an element by another name (step 37a): before a patch
//! applies, the names it targets are rewritten to the elements' own names,
//! by the other names the model declares (`Remove from a Client:` for
//! `A Customer, also called Client, has:`, `- mail address`, a state's or
//! a value's other name). The model keeps each element's own name.

use std::collections::BTreeMap;

use super::super::syntax::{Decl, Document, Ident, MachineItem, Name, Op, Patch, TypeItem};

#[derive(Default)]
struct Names {
    classes: BTreeMap<String, String>,
    /// Class -> other name of an attribute (words) -> its name's words.
    attrs: BTreeMap<String, BTreeMap<Vec<String>, Vec<String>>>,
    /// Enumeration -> other name of a value -> the value.
    values: BTreeMap<String, BTreeMap<String, String>>,
    /// (machine, class) -> other name of a state -> the state.
    states: BTreeMap<(String, String), BTreeMap<String, String>>,
}

fn names(doc: &Document) -> Names {
    let mut n = Names::default();
    for d in &doc.decls {
        match d {
            Decl::Class {
                name,
                synonyms,
                attrs,
                ..
            } => {
                for s in synonyms {
                    n.classes.insert(s.text.clone(), name.text.clone());
                }
                let m = n.attrs.entry(name.text.clone()).or_default();
                for a in attrs {
                    for s in &a.synonyms {
                        m.insert(s.words.clone(), a.name.words.clone());
                    }
                }
            }
            Decl::Enum { name, literals, .. } => {
                n.values.insert(
                    name.text.clone(),
                    literals
                        .iter()
                        .flat_map(|l| {
                            l.synonyms
                                .iter()
                                .map(|s| (s.text.clone(), l.name.text.clone()))
                        })
                        .collect(),
                );
            }
            Decl::StateMachine {
                name,
                context,
                states,
                ..
            } => {
                n.states.insert(
                    (name.text.clone(), context.text.clone()),
                    states
                        .iter()
                        .flat_map(|s| {
                            s.synonyms
                                .iter()
                                .map(|o| (o.text.clone(), s.name.text.clone()))
                        })
                        .collect(),
                );
            }
            _ => {}
        }
    }
    n
}

fn rename(id: &mut Ident, map: Option<&BTreeMap<String, String>>) {
    if let Some(own) = map.and_then(|m| m.get(&id.text)) {
        id.text.clone_from(own);
    }
}

fn rename_words(name: &mut Name, map: Option<&BTreeMap<Vec<String>, Vec<String>>>) {
    if let Some(own) = map.and_then(|m| m.get(&name.words)) {
        name.words.clone_from(own);
    }
}

/// The patch with the names it targets written as the elements' own.
pub(crate) fn canonical(doc: &Document, patch: &Patch) -> Patch {
    let n = names(doc);
    let mut patch = patch.clone();
    let class = |id: &mut Ident| rename(id, Some(&n.classes));
    for op in &mut patch.ops {
        match op {
            Op::Add(decls) | Op::Replace(decls) | Op::Change(decls) => {
                for d in decls {
                    match d {
                        Decl::Class { name, .. } => class(name),
                        Decl::Rule { context, .. }
                        | Decl::Derived { context, .. }
                        | Decl::StateMachine { context, .. } => class(context),
                        _ => {}
                    }
                }
            }
            Op::RemoveElement(name) => class(name),
            Op::RemoveFromType { ty, items } => {
                class(ty);
                for item in items {
                    match item {
                        TypeItem::Attribute(a) => rename_words(a, n.attrs.get(&ty.text)),
                        TypeItem::Literal(l) => rename(l, n.values.get(&ty.text)),
                        _ => {}
                    }
                }
            }
            Op::RemoveFromMachine {
                machine,
                context,
                items,
            } => {
                class(context);
                let states = n.states.get(&(machine.text.clone(), context.text.clone()));
                for item in items {
                    match item {
                        MachineItem::State(s) => rename(s, states),
                        MachineItem::Transition { source, target, .. } => {
                            rename(source, states);
                            rename(target, states);
                        }
                        MachineItem::Action { state, .. } => rename(state, states),
                    }
                }
            }
            _ => {}
        }
    }
    patch
}
