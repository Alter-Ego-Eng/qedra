//! A model as the parts that have an identity, each with its own properties:
//! what two changes of one model are compared and merged on.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::shape::{Way, shapes};
use crate::ir::Model;

/// An element of a model (or a value written for an instance), without its
/// parts.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Node {
    pub class: String,
    /// The key of what it is a part of, and the property that holds it;
    /// empty for the model.
    pub parent: String,
    pub list: String,
    /// Its qualified name, as diagnostics name it.
    pub element: String,
    pub properties: BTreeMap<String, Value>,
    /// The keys of its parts, by the property that holds them, in order.
    pub parts: BTreeMap<String, Vec<String>>,
}

/// The elements of a model by key: the class and the id, or for one told
/// apart among its siblings only, the key of its parent before.
pub(super) type Flat = BTreeMap<String, Node>;

/// The key of the model itself.
pub(super) const ROOT: &str = "";

/// The IR without what follows from the rest of it, which reading the text
/// gives again: the length of a text that states none (the model's maximum)
/// and the kinds of text shipped with qed that the model names. Left in,
/// they would be changes that nobody made.
fn stated(v: &mut Value) {
    match v {
        Value::Object(o) => {
            if o.get("defaultLength") == Some(&Value::Bool(true)) {
                o.insert("length".into(), Value::Null);
            }
            if let Some(Value::Array(formats)) = o.get_mut("formats") {
                formats.retain(|f| f.get("shipped") != Some(&Value::Bool(true)));
            }
            o.values_mut().for_each(stated);
        }
        Value::Array(a) => a.iter_mut().for_each(stated),
        _ => {}
    }
}

pub(super) fn flat(model: &Model) -> serde_json::Result<Flat> {
    let mut json = serde_json::to_value(model)?;
    stated(&mut json);
    let mut out = Flat::new();
    if let Value::Object(o) = json {
        node(o, "Model", None, &mut out);
    }
    Ok(out)
}

fn node(
    mut o: Map<String, Value>,
    class: &str,
    of: Option<(&str, &str, &str)>,
    out: &mut Flat,
) -> String {
    let shape = &shapes()[class];
    let identity = match o.get(&shape.identity) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    let (parent, list, above) = of.unwrap_or_default();
    let (key, element) = match of {
        None => (ROOT.to_string(), identity.clone()),
        Some(_) if shape.identity == "id" => (format!("{class} {identity}"), identity.clone()),
        Some((ROOT, ..)) => (format!("{class} {identity}"), identity.clone()),
        Some(_) => {
            let name = identity.rsplit('.').next().unwrap_or_default();
            (
                format!("{parent} / {class} {identity}"),
                format!("{above}.{name}"),
            )
        }
    };
    let mut properties = BTreeMap::new();
    let mut parts = BTreeMap::new();
    for p in &shape.properties {
        let v = o.remove(&p.name).unwrap_or(Value::Null);
        let Way::Parts { class: of, .. } = &p.way else {
            properties.insert(p.name.clone(), v);
            continue;
        };
        let held = match v {
            Value::Array(a) => a,
            Value::Null => Vec::new(),
            one => vec![one],
        };
        let keys = held
            .into_iter()
            .filter_map(|v| match v {
                Value::Object(o) => Some(node(o, of, Some((&key, &p.name, &element)), out)),
                _ => None,
            })
            .collect();
        parts.insert(p.name.clone(), keys);
    }
    // An identity that is no property of its own is kept to build it again.
    if of.is_some() {
        properties.insert(shape.identity.clone(), Value::String(identity));
    }
    out.insert(
        key.clone(),
        Node {
            class: class.into(),
            parent: parent.into(),
            list: list.into(),
            element,
            properties,
            parts,
        },
    );
    key
}

pub(super) fn json(flat: &Flat, key: &str) -> Value {
    let Some(n) = flat.get(key) else {
        return Value::Null;
    };
    let mut o: Map<String, Value> = n.properties.clone().into_iter().collect();
    for p in &shapes()[&n.class].properties {
        if let Way::Parts { single, .. } = &p.way {
            let mut held = n.parts.get(&p.name).into_iter().flatten();
            let v = if *single {
                held.next().map_or(Value::Null, |k| json(flat, k))
            } else {
                held.map(|k| json(flat, k)).collect()
            };
            o.insert(p.name.clone(), v);
        }
    }
    Value::Object(o)
}

pub(super) fn model(flat: &Flat) -> serde_json::Result<Model> {
    let mut m: Model = serde_json::from_value(json(flat, ROOT))?;
    // Two sides may each have added states: those inside others come after
    // the machine's own, as the language writes them.
    for sm in m.classes.iter_mut().filter_map(|c| c.statemachine.as_mut()) {
        crate::nested::in_order(&mut sm.states);
    }
    Ok(m)
}

/// An element and everything it holds, itself first.
pub(super) fn subtree(flat: &Flat, key: &str) -> Vec<String> {
    let mut out = vec![key.to_string()];
    let mut i = 0;
    while i < out.len() {
        if let Some(n) = flat.get(&out[i]) {
            out.extend(n.parts.values().flatten().cloned());
        }
        i += 1;
    }
    out
}

/// What one change did to an element.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum What {
    /// It was added, with all it holds.
    Added,
    /// It was removed, with all it held.
    Removed,
    /// The property has another value.
    Property(String),
    /// The parts it kept are in another order.
    Order(String),
}

/// One change of one side.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Change {
    pub key: String,
    pub what: What,
}

/// `keys` that are also in `among`, in their order.
pub(super) fn kept(keys: &[String], among: &[String]) -> Vec<String> {
    let set: BTreeSet<&String> = among.iter().collect();
    keys.iter().filter(|k| set.contains(k)).cloned().collect()
}

/// What `side` changed of `base`: the outermost elements added and removed,
/// and each property of the others.
pub(super) fn changes(base: &Flat, side: &Flat) -> Vec<Change> {
    let mut out = Vec::new();
    let mut push = |key: &str, what| {
        out.push(Change {
            key: key.to_string(),
            what,
        });
    };
    for (key, n) in side {
        let Some(b) = base.get(key) else {
            if base.contains_key(&n.parent) {
                push(key, What::Added);
            }
            continue;
        };
        for (p, v) in &n.properties {
            if b.properties.get(p) != Some(v) {
                push(key, What::Property(p.clone()));
            }
        }
        for (p, keys) in &n.parts {
            let was = &b.parts[p];
            if kept(keys, was) != kept(was, keys) {
                push(key, What::Order(p.clone()));
            }
        }
    }
    for (key, b) in base {
        if !side.contains_key(key) && side.contains_key(&b.parent) {
            push(key, What::Removed);
        }
    }
    out
}

/// `base` with only the given ones of the changes of `side`.
pub(super) fn with(base: &Flat, side: &Flat, chosen: &[Change]) -> Flat {
    let mut out = base.clone();
    for c in chosen {
        match &c.what {
            What::Removed => {
                for k in subtree(base, &c.key) {
                    out.remove(&k);
                }
                let b = &base[&c.key];
                if let Some(p) = out.get_mut(&b.parent) {
                    p.parts.get_mut(&b.list).unwrap().retain(|k| *k != c.key);
                }
            }
            What::Added => {
                for k in subtree(side, &c.key) {
                    out.insert(k.clone(), side[&k].clone());
                }
                let n = &side[&c.key];
                let Some(p) = out.get_mut(&n.parent) else {
                    continue;
                };
                // After the nearest part before it that is there.
                let theirs = &side[&n.parent].parts[&n.list];
                let mine = p.parts.get_mut(&n.list).unwrap();
                let i = theirs.iter().position(|k| *k == c.key).unwrap_or(0);
                let before = theirs[..i].iter().rev();
                let at = before
                    .filter_map(|k| mine.iter().position(|m| m == k))
                    .next()
                    .map_or(0, |i| i + 1);
                mine.insert(at, c.key.clone());
            }
            What::Property(p) => {
                if let Some(n) = out.get_mut(&c.key) {
                    n.properties
                        .insert(p.clone(), side[&c.key].properties[p].clone());
                }
            }
            What::Order(p) => {
                if let Some(n) = out.get_mut(&c.key) {
                    let mine = n.parts.get_mut(p).unwrap();
                    let mut order = kept(&side[&c.key].parts[p], mine);
                    let rest: Vec<_> = mine
                        .iter()
                        .filter(|k| !order.contains(k))
                        .cloned()
                        .collect();
                    order.extend(rest);
                    *mine = order;
                }
            }
        }
    }
    out
}
