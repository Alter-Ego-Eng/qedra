//! The three-way merge of elements: `base` and two sides give a model and
//! the conflicts, the same whichever side comes first. Where a conflict is,
//! the model keeps the base, so nobody's side is taken without asking.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::flat::{Flat, Node, ROOT, kept, subtree};
use super::shape::{Holds, Way, references, shapes};
use crate::rules::MergeRule;

/// Two changes that cannot be held together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Clash {
    pub rule: MergeRule,
    pub key: String,
    /// The property both changed; none: the element as a whole.
    pub property: Option<String>,
    /// For an element removed: the elements that use it, by key.
    pub dependents: Vec<String>,
    /// The names of a renamed element: in the base, in ours and in theirs.
    pub names: Option<[Option<String>; 3]>,
}

#[derive(Debug, Default)]
pub(super) struct Three {
    pub flat: Flat,
    pub clashes: Vec<Clash>,
    /// What both sides did alike: the element, and the property if one.
    pub same: Vec<(String, Option<String>)>,
}

pub(super) fn merge(base: &Flat, ours: &Flat, theirs: &Flat) -> Three {
    let mut out = Three::default();
    part(base, ours, theirs, ROOT, &mut out);
    left(base, ours, theirs, &mut out);
    out
}

/// Whether an element and all it holds are the same on both.
fn equal(a: &Flat, b: &Flat, key: &str) -> bool {
    subtree(a, key).iter().all(|k| a.get(k) == b.get(k))
}

/// Copy an element with all it holds.
fn copy(from: &Flat, key: &str, to: &mut Flat) {
    for k in subtree(from, key) {
        if let Some(n) = from.get(&k) {
            to.insert(k, n.clone());
        }
    }
}

/// Merge one element that both sides have, and its parts.
fn part(b: &Flat, o: &Flat, t: &Flat, key: &str, out: &mut Three) {
    let (nb, no, nt) = (&b[key], &o[key], &t[key]);
    let mut node = Node {
        properties: BTreeMap::new(),
        parts: BTreeMap::new(),
        ..nb.clone()
    };
    for p in &shapes()[&nb.class].properties {
        if let Way::Parts { single, .. } = &p.way {
            let lists = [nb, no, nt].map(|n| n.parts[&p.name].as_slice());
            let keys = parts(b, o, t, (key, &p.name, *single), lists, out);
            node.parts.insert(p.name.clone(), keys);
            continue;
        }
        let [vb, vo, vt] = [nb, no, nt].map(|n| &n.properties[&p.name]);
        let v = if vo == vt {
            if vo != vb {
                out.same.push((key.into(), Some(p.name.clone())));
            }
            vo.clone()
        } else if vo == vb {
            vt.clone()
        } else if vt == vb {
            vo.clone()
        } else if p.way == Way::Items {
            items(vb, vo, vt)
        } else {
            out.clashes.push(Clash {
                rule: MergeRule::MProperty,
                key: key.into(),
                property: Some(p.name.clone()),
                dependents: Vec::new(),
                names: None,
            });
            vb.clone()
        };
        node.properties.insert(p.name.clone(), v);
    }
    let identity = &shapes()[&nb.class].identity;
    if let Some(id) = nb.properties.get(identity) {
        node.properties
            .entry(identity.clone())
            .or_insert_with(|| id.clone());
    }
    out.flat.insert(key.into(), node);
}

/// Texts or references: those of the base that neither side removed, and
/// those either side added.
fn items(b: &Value, o: &Value, t: &Value) -> Value {
    let [b, o, t] = [b, o, t].map(|v| match v {
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect::<Vec<_>>(),
        _ => Vec::new(),
    });
    let there: Vec<String> = union(&b, &o, &t)
        .into_iter()
        .filter(|k| {
            let (io, it) = (o.contains(k), t.contains(k));
            if b.contains(k) { io && it } else { io || it }
        })
        .collect();
    // Which of two orders is meant is asked for elements, not for these.
    let (order, _) = sequence(&b, &o, &t, &there);
    order.into_iter().map(Value::String).collect()
}

fn union(b: &[String], o: &[String], t: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let all = b.iter().chain(o).chain(t);
    all.filter(|k| seen.insert(k.as_str())).cloned().collect()
}

/// The parts of a list, merged each and put in order.
fn parts(
    b: &Flat,
    o: &Flat,
    t: &Flat,
    (of, list, single): (&str, &str, bool),
    [lb, lo, lt]: [&[String]; 3],
    out: &mut Three,
) -> Vec<String> {
    let clash = |rule, key: &str| Clash {
        rule,
        key: key.into(),
        property: None,
        dependents: Vec::new(),
        names: None,
    };
    let mut there = Vec::new();
    for key in union(lb, lo, lt) {
        let k = key.as_str();
        let (ib, io, it) = (b.contains_key(k), o.contains_key(k), t.contains_key(k));
        match (ib, io, it) {
            (true, true, true) => part(b, o, t, k, out),
            // Removed by one side: nothing may be lost of the other's.
            (true, true, false) | (true, false, true) => {
                if equal(b, if io { o } else { t }, k) {
                    continue;
                }
                out.clashes.push(clash(MergeRule::MRemoved, k));
                copy(b, k, &mut out.flat);
            }
            (true, false, false) => {
                out.same.push((k.into(), None));
                continue;
            }
            (false, true, true) => {
                if !equal(o, t, k) {
                    out.clashes.push(clash(MergeRule::MName, k));
                    continue;
                }
                out.same.push((k.into(), None));
                copy(o, k, &mut out.flat);
            }
            (false, true, false) => copy(o, k, &mut out.flat),
            (false, false, _) => copy(t, k, &mut out.flat),
        }
        there.push(key);
    }
    // Two different parts where one can be.
    if single && there.len() > 1 {
        out.clashes
            .push(clash(MergeRule::MName, &there[there.len() - 1]));
        for k in there.iter().filter(|k| !lb.contains(k)) {
            for gone in subtree(&out.flat, k) {
                out.flat.remove(&gone);
            }
        }
        there.retain(|k| lb.contains(k));
        return there;
    }
    let (order, agreed) = sequence(lb, lo, lt, &there);
    if !agreed {
        out.clashes.push(Clash {
            property: Some(list.into()),
            ..clash(MergeRule::MOrder, of)
        });
    }
    order
}

/// The items `there` in one order: those of the base in the order of the
/// side that moved them, if one did; each new one after the item it follows on
/// its side. New ones of both sides at one place go by name, so that the
/// result does not depend on which side comes first. False when both sides
/// moved items and disagree: the order is then the base's.
pub(super) fn sequence(
    b: &[String],
    o: &[String],
    t: &[String],
    there: &[String],
) -> (Vec<String>, bool) {
    let common: Vec<String> = there
        .iter()
        .filter(|k| o.contains(k) && t.contains(k))
        .cloned()
        .collect();
    let (co, ct) = (kept(o, &common), kept(t, &common));
    let known = kept(b, &common);
    let (mo, mt) = (kept(&co, &known) != known, kept(&ct, &known) != known);
    let (mut order, agreed) = if co == ct {
        (co, true)
    } else {
        match (mo, mt) {
            (true, false) => (co, true),
            (false, true) => (ct, true),
            // Neither moved a known one: they differ in what both added.
            (false, false) => (co.clone().min(ct), true),
            (true, true) => {
                let mut order = known.clone();
                let new = kept(&co.min(ct), &common);
                order.extend(new.into_iter().filter(|k| !known.contains(k)));
                (order, false)
            }
        }
    };
    // What one side alone has, in runs after the common item before them.
    let mut runs: BTreeMap<Option<String>, Vec<Vec<String>>> = BTreeMap::new();
    for (side, other) in [(o, t), (t, o)] {
        let mut after = None;
        let mut run: Vec<String> = Vec::new();
        for k in kept(side, there) {
            if other.contains(&k) {
                if !run.is_empty() {
                    let runs = runs.entry(after.take()).or_default();
                    runs.push(std::mem::take(&mut run));
                }
                after = Some(k);
            } else {
                run.push(k);
            }
        }
        if !run.is_empty() {
            runs.entry(after).or_default().push(run);
        }
    }
    for (after, mut new) in runs {
        new.sort();
        let at = after.map_or(0, |a| {
            order
                .iter()
                .position(|k| *k == a)
                .map_or(order.len(), |i| i + 1)
        });
        order.splice(at..at, new.into_iter().flatten());
    }
    (order, agreed)
}

/// The ids an element's own properties hold, but for its own.
pub(super) fn uses(n: &Node) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (p, v) in &n.properties {
        walk(v, references()[&n.class].get(p), &mut |id, own| {
            if !own {
                out.insert(id.to_string());
            }
        });
    }
    out
}

/// Every id in a value of the metamodel, and whether it is the value's own.
pub(super) fn walk(v: &Value, holds: Option<&Holds>, f: &mut dyn FnMut(&str, bool)) {
    match (v, holds) {
        (Value::Array(a), _) => a.iter().for_each(|x| walk(x, holds, f)),
        (Value::String(s), Some(Holds::Id { own })) => f(s, *own),
        (Value::Object(o), Some(Holds::Objects(class))) => {
            let all = references();
            // A kind of an abstract class is tagged with its name.
            let (class, o) = match o.iter().next() {
                Some((kind, Value::Object(inner)))
                    if o.len() == 1 && all.contains_key(kind) && !all[class].contains_key(kind) =>
                {
                    (kind, inner)
                }
                _ => (class, o),
            };
            for (p, v) in o {
                walk(v, all[class].get(p), f);
            }
        }
        _ => {}
    }
}

/// Elements one side removed that what the other side changed uses: the
/// element is put back, and asked about.
fn left(b: &Flat, o: &Flat, t: &Flat, out: &mut Three) {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let by_id = |flat: &Flat| -> BTreeMap<String, String> {
        flat.iter()
            .map(|(k, n)| (n.element.clone(), k.clone()))
            .collect()
    };
    let was = by_id(b);
    let there: BTreeSet<String> = by_id(&out.flat).into_keys().collect();
    for (remover, user) in [(o, t), (t, o)] {
        for (key, n) in &out.flat {
            // Of the user's own: changed or new on their side.
            if user.get(key) != Some(n) || b.get(key) == Some(n) {
                continue;
            }
            for id in uses(n) {
                if let Some(gone) = was.get(&id)
                    && !there.contains(&id)
                    && !remover.contains_key(gone)
                {
                    found.entry(gone.clone()).or_default().push(key.clone());
                }
            }
        }
    }
    for (key, mut dependents) in found {
        dependents.sort();
        dependents.dedup();
        out.clashes.push(Clash {
            rule: MergeRule::MRemoved,
            key,
            property: None,
            dependents,
            names: None,
        });
    }
}
