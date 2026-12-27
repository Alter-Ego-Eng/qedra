//! What a person decides about a conflict (roadmap step 61d): one side, or
//! for a range, the one that holds both. The decision is made into both
//! sides, so that they no longer differ there.

use std::collections::BTreeMap;

use serde_json::Value;

use super::flat::{Flat, kept, subtree};
use super::three::{self, Clash};
use crate::rules::MergeRule;

/// What is taken where two changes conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Take {
    Ours,
    Theirs,
    /// Of two ranges, the one that holds the values of both.
    Wider,
}

impl Take {
    pub const ALL: [Take; 3] = [Take::Ours, Take::Theirs, Take::Wider];

    pub fn name(self) -> &'static str {
        match self {
            Take::Ours => "ours",
            Take::Theirs => "theirs",
            Take::Wider => "wider",
        }
    }

    pub fn of(name: &str) -> Option<Take> {
        Take::ALL.into_iter().find(|t| t.name() == name)
    }
}

/// Decisions by the qualified name of the element.
pub type Takes = BTreeMap<String, Take>;

/// Makes the decisions into both sides; the elements decided about.
pub(super) fn decide(b: &Flat, sides: [&mut Flat; 2], takes: &Takes) -> Vec<String> {
    let [o, t] = sides;
    let mut used = Vec::new();
    // One decision may leave another to make (a rule on what is kept).
    for _ in 0..=takes.len() {
        let clashes = three::merge(b, o, t).clashes;
        let mut decided = false;
        for c in &clashes {
            let node = [b, &*o, &*t].iter().find_map(|f| f.get(&c.key)).cloned();
            let Some((element, take)) =
                node.and_then(|n| takes.get(&n.element).map(|t| (n.element, *t)))
            else {
                continue;
            };
            if one(b, o, t, c, take) {
                decided = true;
                used.push(element);
            }
        }
        if !decided {
            break;
        }
    }
    used
}

fn one(b: &Flat, o: &mut Flat, t: &mut Flat, c: &Clash, take: Take) -> bool {
    let (from, to) = match take {
        Take::Theirs => (&*t, &mut *o),
        _ => (&*o, &mut *t),
    };
    match (&c.rule, &c.property, take) {
        (MergeRule::MProperty, Some(p), Take::Wider) => {
            let of = |f: &Flat| f.get(&c.key).map(|n| n.properties[p].clone());
            let (Some(x), Some(y)) = (of(o), of(t)) else {
                return false;
            };
            let Some(v) = (p == "range").then(|| wider(&x, &y)).flatten() else {
                return false;
            };
            for f in [o, t] {
                let n = f.get_mut(&c.key).expect("on both sides");
                n.properties.insert(p.clone(), v.clone());
            }
            true
        }
        (_, _, Take::Wider) => false,
        (MergeRule::MProperty, Some(p), _) => {
            let v = from[&c.key].properties[p].clone();
            let n = to.get_mut(&c.key).expect("on both sides");
            n.properties.insert(p.clone(), v);
            true
        }
        (MergeRule::MOrder, Some(p), _) => {
            let order = from[&c.key].parts[p].clone();
            let mine = to.get_mut(&c.key).expect("on both sides");
            let mine = mine.parts.get_mut(p).expect("the parts");
            let mut now = kept(&order, mine);
            now.extend(mine.iter().filter(|k| !order.contains(k)).cloned());
            *mine = now;
            true
        }
        (MergeRule::MName | MergeRule::MRemoved, ..) => {
            let from = from.clone();
            // The other side has the element as this one, or not at all;
            // what it has that uses an element taken away goes too.
            put(&from, to, &c.key, b);
            if !from.contains_key(&c.key) {
                for k in &c.dependents {
                    put(&from, to, k, b);
                }
            }
            true
        }
        _ => false,
    }
}

/// `to` with the element, and all it holds, as `from` has it.
fn put(from: &Flat, to: &mut Flat, key: &str, base: &Flat) {
    let Some(place) = [from, &*to, base].iter().find_map(|f| f.get(key)).cloned() else {
        return;
    };
    for k in subtree(to, key) {
        to.remove(&k);
    }
    for k in subtree(from, key) {
        if let Some(n) = from.get(&k) {
            to.insert(k, n.clone());
        }
    }
    let there = from.contains_key(key);
    let order = from
        .get(&place.parent)
        .map(|p| p.parts[&place.list].clone());
    if let Some(p) = to.get_mut(&place.parent) {
        let list = p.parts.get_mut(&place.list).expect("the list it is in");
        if !there {
            list.retain(|k| k != key);
        } else if !list.contains(&key.to_string()) {
            // After the nearest part before it.
            let order = order.unwrap_or_default();
            let before = order.iter().take_while(|k| *k != key);
            let before: Vec<&String> = before.collect();
            let at = before
                .iter()
                .rev()
                .find_map(|k| list.iter().position(|m| m == *k))
                .map_or(0, |i| i + 1);
            list.insert(at, key.to_string());
        }
    }
}

/// The range that holds the values of both, when both have two bounds.
fn wider(x: &Value, y: &Value) -> Option<Value> {
    let (x, y) = (x.as_object()?, y.as_object()?);
    if x["decimals"] != y["decimals"] || !x["unbounded"].is_null() || !y["unbounded"].is_null() {
        return None;
    }
    let mut out = x.clone();
    for (bound, excluded, less) in [("min", "minExcluded", true), ("max", "maxExcluded", false)] {
        let (a, b) = (x[bound].as_i64()?, y[bound].as_i64()?);
        let other = if a == b {
            y[excluded] == Value::Bool(false)
        } else {
            (b < a) == less
        };
        if other {
            out.insert(bound.into(), y[bound].clone());
            out.insert(excluded.into(), y[excluded].clone());
        }
    }
    Some(Value::Object(out))
}
