//! The change set of a model change: every changed element, classified as
//! added, removed, changed, renamed or moved, each with one sentence in the
//! words of the language. Reviews show the sentences first (reviewers made
//! two to three times fewer errors with prose than with a diff tree,
//! Störrle 2013), then one merged diagram drawn from the same set.
//!
//! A patch only adds, replaces and removes, so renames and moves are found,
//! deterministically. Renames are those a merge finds
//! (`qed_model::merging`), which knows from the metamodel what names an
//! element: each is followed in the model before, and what is then as in the
//! model after changed only because it mentions the renamed element (a
//! transition from a renamed state, a rule using a renamed attribute): it is
//! folded under the rename. A move is an element that is gone and one that is
//! new of the same kind, name and line, in another declaration.

use std::collections::{BTreeMap, BTreeSet};

use qed_model::ir::Model;
use qed_model::merging;
use qed_model::tuml::names::{self, replace_word};
use qed_model::tuml::{self, Element, ElementKind, PrintError};
use serde_json::{Value, json};

use crate::diff::{ChangeKind, between};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Added,
    Changed,
    Renamed,
    Moved,
    Removed,
}

impl Kind {
    pub fn words(self) -> &'static str {
        match self {
            Kind::Added => "added",
            Kind::Changed => "changed",
            Kind::Renamed => "renamed",
            Kind::Moved => "moved",
            Kind::Removed => "removed",
        }
    }

    /// The mark of the kind in diagrams and terminals.
    pub fn sign(self) -> &'static str {
        match self {
            Kind::Added => "+",
            Kind::Changed => "~",
            Kind::Renamed => "⇄",
            Kind::Moved => "↷",
            Kind::Removed => "-",
        }
    }
}

/// One change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub before: Option<Element>,
    pub after: Option<Element>,
    /// The sentence that says what changed.
    pub sentence: String,
    /// Elements that changed only because they mention this one (for a
    /// rename): folded under it.
    pub follows: Vec<Element>,
    /// The element before, as the renames of the others leave it: what is
    /// compared with the element after.
    pub(crate) base: Option<Element>,
}

/// Two states of a model compared.
#[derive(Debug, Clone)]
pub struct Comparison<'m> {
    pub old: &'m Model,
    pub new: &'m Model,
    /// The state before, with the renames followed: an element of both has
    /// one identifier in it and in the state after.
    pub followed: Model,
    /// Added and changed elements in the order of the new model, then renamed
    /// and moved ones, then removed ones.
    pub items: Vec<Item>,
}

impl Item {
    /// The element after the change, or as it would be called then.
    pub(crate) fn current(&self) -> &Element {
        self.after
            .as_ref()
            .or(self.base.as_ref())
            .expect("a change has an element")
    }

    /// The element after the change, or before if it was removed.
    pub fn element(&self) -> &Element {
        self.after
            .as_ref()
            .or(self.before.as_ref())
            .expect("a change has an element")
    }

    pub fn to_json(&self) -> Value {
        let side = |x: &Option<Element>| {
            x.as_ref().map_or(
                Value::Null,
                |x| json!({"id": x.id, "owner": x.owner, "text": x.text}),
            )
        };
        json!({
            "change": self.kind.words(),
            "kind": self.element().kind.words(),
            "sentence": self.sentence,
            "before": side(&self.before),
            "after": side(&self.after),
            "follows": self.follows.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        })
    }
}

/// The name an element is known by, as written.
pub fn name(e: &Element) -> String {
    match e.kind {
        ElementKind::Attribute | ElementKind::End | ElementKind::Slot => e
            .text
            .split(':')
            .next()
            .unwrap_or(&e.text)
            .trim()
            .to_string(),
        ElementKind::Rule | ElementKind::Preference => e
            .text
            .split('"')
            .nth(1)
            .map_or_else(|| e.text.clone(), |n| format!("\"{n}\"")),
        ElementKind::Operation | ElementKind::Query | ElementKind::Derived => {
            names::words(names::last_segment(&e.id))
        }
        ElementKind::Transition => e.text.trim_end_matches(':').to_string(),
        ElementKind::Right => format!("\"{}\"", e.text.trim_end_matches('.')),
        ElementKind::Model => e.text.clone(),
        _ => names::last_segment(&e.id).to_string(),
    }
}

fn where_(owner: &str) -> String {
    if owner.is_empty() {
        "the model".into()
    } else {
        owner.to_string()
    }
}

/// The parts of two lines that differ, word by word, after their common
/// beginning and end.
pub(crate) fn differing(a: &str, b: &str) -> (String, String) {
    // Words, across lines: a query or an operation spans several.
    let (x, y): (Vec<&str>, Vec<&str>) = (
        a.split_whitespace().collect(),
        b.split_whitespace().collect(),
    );
    let p = x.iter().zip(&y).take_while(|(u, v)| u == v).count();
    let s = x[p..]
        .iter()
        .rev()
        .zip(y[p..].iter().rev())
        .take_while(|(u, v)| u == v)
        .count();
    let (a, b) = (x[p..x.len() - s].join(" "), y[p..y.len() - s].join(" "));
    // A comma both sides end with belongs to the sentence around them.
    match (a.strip_suffix(','), b.strip_suffix(',')) {
        (Some(a), Some(b)) => (a.to_string(), b.to_string()),
        _ => (a, b),
    }
}

fn sentence(kind: Kind, before: Option<&Element>, after: Option<&Element>) -> String {
    let e = after.or(before).expect("an element");
    let what = e.kind.words();
    let label = |e: &Element| match e.kind {
        // A transition by its event and states; its guard and effects are
        // in the diff.
        ElementKind::Transition => {
            let n = name(e);
            let short = n.split(" if ").next().unwrap_or(&n);
            let short = short.split(", then ").next().unwrap_or(short);
            format!("\"{short}\"")
        }
        // `entering Running`: what it does is in the diff.
        ElementKind::Action => {
            let n = name(e);
            format!("\"{}\"", n.split(", ").next().unwrap_or(&n))
        }
        _ => name(e),
    };
    match (kind, before, after) {
        (Kind::Added, _, Some(a))
            if a.owner.is_empty() || a.owner == names::last_segment(&a.id) =>
        {
            format!("add the {what} {}", label(a))
        }
        (Kind::Added, _, Some(a)) => format!("add the {what} {} to {}", label(a), a.owner),
        (Kind::Removed, Some(b), _)
            if b.owner.is_empty() || b.owner == names::last_segment(&b.id) =>
        {
            format!("remove the {what} {}", label(b))
        }
        (Kind::Removed, Some(b), _) => format!("remove the {what} {} from {}", label(b), b.owner),
        (Kind::Renamed, Some(b), Some(a)) if a.owner == names::last_segment(&a.id) => {
            format!("rename the {what} {} to {}", label(b), label(a))
        }
        (Kind::Renamed, Some(b), Some(a)) => {
            format!(
                "rename the {what} {} of {} to {}",
                label(b),
                where_(&a.owner),
                label(a)
            )
        }
        (Kind::Moved, Some(b), Some(a)) => format!(
            "move the {what} {} from {} to {}",
            label(a),
            where_(&b.owner),
            where_(&a.owner)
        ),
        (Kind::Changed, Some(b), Some(a))
            if b.text == a.text && a.owner == names::last_segment(&a.id) =>
        {
            format!("reword the description of the {what} {}", label(a))
        }
        (Kind::Changed, Some(b), Some(a)) if b.text == a.text => {
            format!(
                "reword the description of the {what} {} of {}",
                label(a),
                where_(&a.owner)
            )
        }
        (Kind::Changed, Some(b), Some(a)) => {
            let (x, y) = differing(&b.text, &a.text);
            let of = if e.kind == ElementKind::Model || a.owner.is_empty() || a.owner == a.id {
                String::new()
            } else {
                format!(" of {}", a.owner)
            };
            match (x.is_empty(), y.is_empty()) {
                (true, false) => format!("change the {what} {}{of}: add \"{y}\"", label(a)),
                (false, true) => format!("change the {what} {}{of}: remove \"{x}\"", label(b)),
                _ => format!(
                    "change the {what} {}{of}: \"{x}\" becomes \"{y}\"",
                    label(b)
                ),
            }
        }
        _ => format!("{} the {what}", kind.words()),
    }
}

/// The change set from `old` to `new`, in the order of `diff`: added and
/// changed elements in the order of the new model, then removed ones.
pub fn change_set(old: &Model, new: &Model) -> Result<Vec<Item>, PrintError> {
    Ok(compare(old, new)?.items)
}

/// What tells an element from the others: a model may be called as a class of
/// its own.
fn key(e: &Element) -> (ElementKind, &str) {
    (e.kind, e.id.as_str())
}

/// Compare two states of a model.
pub fn compare<'m>(old: &'m Model, new: &'m Model) -> Result<Comparison<'m>, PrintError> {
    let renames = merging::renames_told(old, new).map_err(|message| PrintError {
        element: old.name.clone(),
        message,
    })?;
    let written = tuml::elements(old)?;
    let after = tuml::elements(new)?;
    let named = |e: &Element, id: &str| e.kind != ElementKind::Model && e.id == id;
    // The elements before, one place for each: following a rename changes
    // words and identifiers, never what there is.
    let mut now = written.clone();
    let mut words: Vec<(String, String)> = Vec::new();
    // Each rename: the place of its element, and those of what follows it.
    let mut pairs: Vec<(usize, Element, Vec<usize>)> = Vec::new();
    let mut following: BTreeSet<usize> = BTreeSet::new();
    for r in &renames {
        let next = tuml::elements(&r.model)?;
        let at = now.iter().position(|e| named(e, &r.old));
        let mut follow = Vec::new();
        for (i, (was, is)) in now.iter().zip(&next).enumerate() {
            if was.text != is.text && Some(i) != at && following.insert(i) {
                follow.push(i);
            }
        }
        if let Some((at, a)) = at.zip(after.iter().find(|e| named(e, &r.new))) {
            words.push((name(&now[at]), name(&next[at])));
            pairs.push((at, a.clone(), follow));
        }
        now = next;
    }
    // A description that only calls it by its new name follows too.
    let place: BTreeMap<_, usize> = after.iter().enumerate().map(|(i, e)| (key(e), i)).collect();
    for (i, e) in now.iter_mut().enumerate() {
        let Some(d) = &e.description else { continue };
        let is = place.get(&key(e)).map(|k| &after[*k].description);
        let same = |d: &str| is.and_then(|x| x.as_deref()) == Some(d);
        let mut all = d.clone();
        for (k, (from, to)) in words.iter().enumerate() {
            all = replace_word(&all, from, to);
            if d != &all && same(&all) {
                if i != pairs[k].0 && following.insert(i) {
                    pairs[k].2.push(i);
                }
                e.description = Some(all);
                break;
            }
        }
    }
    let mut added: Vec<Option<Element>> = Vec::new();
    let mut removed: Vec<Option<Element>> = Vec::new();
    let mut changed: Vec<(Element, Element)> = Vec::new();
    for c in between(&now, &after) {
        match c.kind {
            ChangeKind::Added => added.push(c.after),
            ChangeKind::Removed => removed.push(c.before),
            ChangeKind::Changed => {
                changed.push((c.before.expect("before"), c.after.expect("after")));
            }
        }
    }
    // The element as it was written before.
    let places: BTreeMap<_, usize> = now.iter().enumerate().map(|(i, e)| (key(e), i)).collect();
    let was = |e: &Element| written[places[&key(e)]].clone();
    // A move counts only when it is the only candidate on both sides.
    let moves = |a: &Element, r: &Element| {
        a.kind == r.kind && a.owner != r.owner && name(a) == name(r) && a.text == r.text
    };
    let mut moved: Vec<(Element, Element)> = Vec::new();
    for i in 0..removed.len() {
        let Some(r) = removed[i].clone() else {
            continue;
        };
        if matches!(
            r.kind,
            ElementKind::Model | ElementKind::Transition | ElementKind::Class | ElementKind::Enum
        ) {
            continue;
        }
        let to: Vec<usize> = (0..added.len())
            .filter(|&j| added[j].as_ref().is_some_and(|a| moves(a, &r)))
            .collect();
        if let [j] = to.as_slice() {
            let a = added[*j].clone().expect("candidate");
            let alike = |x: &&Element| x.kind == a.kind && name(x) == name(&a) && x.text == a.text;
            if removed.iter().flatten().filter(alike).count() == 1 {
                moved.push((r, a));
                removed[i] = None;
                added[*j] = None;
            }
        }
    }
    let mut items = Vec::new();
    for e in added.into_iter().flatten() {
        items.push(Item {
            kind: Kind::Added,
            sentence: sentence(Kind::Added, None, Some(&e)),
            before: None,
            base: None,
            after: Some(e),
            follows: Vec::new(),
        });
    }
    for (b, a) in changed {
        items.push(Item {
            kind: Kind::Changed,
            sentence: sentence(Kind::Changed, Some(&b), Some(&a)),
            before: Some(was(&b)),
            base: Some(b),
            after: Some(a),
            follows: Vec::new(),
        });
    }
    let own: BTreeSet<_> = items
        .iter()
        .filter_map(|i| i.base.as_ref())
        .map(key)
        .collect();
    let mut told = Vec::new();
    pairs.sort_by_key(|p| p.0);
    let heads: BTreeSet<usize> = pairs.iter().map(|p| p.0).collect();
    for (at, a, follow) in pairs {
        let r = written[at].clone();
        // What changes otherwise too is a change of its own, and what is
        // removed follows nothing.
        let follows: Vec<Element> = follow
            .into_iter()
            .filter(|i| !heads.contains(i) && !own.contains(&key(&now[*i])))
            .filter_map(|i| place.get(&key(&now[i])).map(|k| after[*k].clone()))
            .collect();
        let mut s = sentence(Kind::Renamed, Some(&r), Some(&a));
        if !follows.is_empty() {
            s += &format!(
                " ({} {} that mention{} it follow{})",
                follows.len(),
                if follows.len() == 1 {
                    "element"
                } else {
                    "elements"
                },
                if follows.len() == 1 { "s" } else { "" },
                if follows.len() == 1 { "s" } else { "" },
            );
        }
        told.push(Item {
            kind: Kind::Renamed,
            sentence: s,
            before: Some(r),
            base: Some(now[at].clone()),
            after: Some(a),
            follows,
        });
    }
    items.append(&mut told);
    for (r, a) in moved {
        items.push(Item {
            kind: Kind::Moved,
            sentence: sentence(Kind::Moved, Some(&r), Some(&a)),
            before: Some(was(&r)),
            base: Some(r),
            after: Some(a),
            follows: Vec::new(),
        });
    }
    for e in removed.into_iter().flatten() {
        items.push(Item {
            kind: Kind::Removed,
            sentence: sentence(Kind::Removed, Some(&e), None),
            before: Some(was(&e)),
            base: Some(e),
            after: None,
            follows: Vec::new(),
        });
    }
    Ok(Comparison {
        old,
        new,
        followed: renames.into_iter().last().map_or(old.clone(), |r| r.model),
        items,
    })
}

/// The count of each kind of change, as a badge: `+2 ~1 ⇄1 -1`.
pub fn badge(items: &[Item]) -> String {
    let parts: Vec<String> = [
        Kind::Added,
        Kind::Changed,
        Kind::Renamed,
        Kind::Moved,
        Kind::Removed,
    ]
    .into_iter()
    .filter_map(|k| {
        let n = items.iter().filter(|i| i.kind == k).count();
        (n > 0).then(|| format!("{}{n}", k.sign()))
    })
    .collect();
    if parts.is_empty() {
        "no change".into()
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qed_model::tuml;

    /// The pump without its requirements: these tests edit its text, and
    /// the requirements would name what they rename or remove.
    static PUMP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let text = include_str!("../../../model/domain/pump.tuml");
        let end = text.find("\nRequirement ").map_or(text.len(), |i| i + 1);
        text[..end].to_string()
    });

    fn set(new: &str) -> Vec<Item> {
        change_set(&tuml::parse(&PUMP).unwrap(), &tuml::parse(new).unwrap()).unwrap()
    }

    #[test]
    fn a_renamed_state_is_one_change_with_its_transitions_folded() {
        let new = PUMP.replace("Programmed", "Ready");
        let items = set(&new);
        assert_eq!(items.len(), 1, "{items:#?}");
        assert_eq!(items[0].kind, Kind::Renamed);
        assert!(
            items[0]
                .sentence
                .starts_with("rename the state Programmed of Pump to Ready"),
            "{}",
            items[0].sentence
        );
        assert!(!items[0].follows.is_empty());
        assert_eq!(badge(&items), "⇄1");
    }

    #[test]
    fn a_renamed_attribute_folds_the_rule_and_effects_using_it() {
        let new = PUMP.replace("delivered", "infused");
        let items = set(&new);
        assert_eq!(items.len(), 1, "{items:#?}");
        assert_eq!(items[0].kind, Kind::Renamed);
        assert!(items[0].sentence.contains("delivered of Pump to infused"));
    }

    #[test]
    fn a_changed_range_says_what_changed() {
        let new = PUMP.replace(
            "rate: integer from 0 to 1200",
            "rate: integer from 0 to 1500",
        );
        let items = set(&new);
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].sentence,
            "change the attribute rate of Pump: \"1200\" becomes \"1500\""
        );
    }

    #[test]
    fn added_and_removed() {
        let new = PUMP.replace("  - on pause, Running becomes Paused\n", "")
            .replace(
                "after 9 the pump must be serviced.\n",
                "after 9 the pump must be serviced.\n  - serial: integer from 0 to 99999, initially 0\n",
            );
        let items = set(&new);
        let kinds: Vec<Kind> = items.iter().map(|i| i.kind).collect();
        assert_eq!(kinds, [Kind::Added, Kind::Removed], "{items:#?}");
        assert_eq!(items[0].sentence, "add the attribute serial to Pump");
        assert_eq!(
            items[1].sentence,
            "remove the transition \"on pause, Running becomes Paused\" from Pump"
        );
        assert_eq!(badge(&items), "+1 -1");
    }
}
