//! The change set of a model change: every changed element, classified as
//! added, removed, changed, renamed or moved, each with one sentence in the
//! words of the language. Reviews show the sentences first (reviewers made
//! two to three times fewer errors with prose than with a diff tree,
//! Störrle 2013), then one merged diagram drawn from the same set.
//!
//! A patch only adds, replaces and removes, so renames and moves are found
//! here, deterministically: a removed and an added element of the same kind
//! whose lines are the same once the name is set aside are a rename (same
//! owner) or a move (same name, another owner). Elements that changed only
//! because they mention a renamed element (a transition from a renamed
//! state, a rule using a renamed attribute) are folded under the rename.

use qed_model::ir::Model;
use qed_model::tuml::{Element, ElementKind, PrintError, names};
use serde_json::{Value, json};

use crate::diff::{ChangeKind, diff};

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
}

impl Item {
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
        ElementKind::Rule => e
            .text
            .split('"')
            .nth(1)
            .map_or_else(|| e.text.clone(), |n| format!("\"{n}\"")),
        ElementKind::Operation | ElementKind::Query | ElementKind::Derived => {
            names::words(names::last_segment(&e.id))
        }
        ElementKind::Transition => e.text.trim_end_matches(':').to_string(),
        ElementKind::Model => e.text.clone(),
        _ => names::last_segment(&e.id).to_string(),
    }
}

/// The line with the element's own name set aside, to compare an element
/// with a renamed or moved one.
fn body(e: &Element) -> String {
    let n = name(e);
    let t = e.text.replacen(&n, "\u{0}", 1);
    // A rename may also reword the name in the description.
    let d = replace_word(e.description.as_deref().unwrap_or(""), &n, "\u{0}");
    format!("{t}\u{1}{d}")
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
fn differing(a: &str, b: &str) -> (String, String) {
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
    let d = diff(old, new)?;
    let mut added: Vec<Option<Element>> = Vec::new();
    let mut removed: Vec<Option<Element>> = Vec::new();
    let mut changed: Vec<(Element, Element)> = Vec::new();
    for c in d {
        match c.kind {
            ChangeKind::Added => added.push(c.after),
            ChangeKind::Removed => removed.push(c.before),
            ChangeKind::Changed => {
                changed.push((c.before.expect("before"), c.after.expect("after")));
            }
        }
    }
    // Pairs of a removed and an added element: renames, then moves. A pair
    // counts only when it is the only candidate on both sides.
    let mut pairs: Vec<(Kind, Element, Element)> = Vec::new();
    for kind in [Kind::Renamed, Kind::Moved] {
        for i in 0..removed.len() {
            let Some(r) = removed[i].clone() else {
                continue;
            };
            if matches!(
                r.kind,
                ElementKind::Model
                    | ElementKind::Transition
                    | ElementKind::Class
                    | ElementKind::Enum
                    | ElementKind::TextFormat
            ) {
                continue;
            }
            let fits = |a: &Element| {
                a.kind == r.kind
                    && match kind {
                        Kind::Renamed => {
                            a.owner == r.owner && name(a) != name(&r) && body(a) == body(&r)
                        }
                        _ => a.owner != r.owner && name(a) == name(&r) && a.text == r.text,
                    }
            };
            let candidates: Vec<usize> = (0..added.len())
                .filter(|&j| added[j].as_ref().is_some_and(fits))
                .collect();
            if let [j] = candidates.as_slice() {
                let a = added[*j].clone().expect("candidate");
                let rivals = removed
                    .iter()
                    .flatten()
                    .filter(|x| {
                        x.kind == a.kind
                            && match kind {
                                Kind::Renamed => x.owner == a.owner && body(x) == body(&a),
                                _ => name(x) == name(&a) && x.text == a.text,
                            }
                    })
                    .count();
                if rivals == 1 {
                    pairs.push((kind, r, a));
                    removed[i] = None;
                    added[*j] = None;
                }
            }
        }
    }
    // What changed only because it mentions a renamed element.
    let renames: Vec<(String, String, String)> = pairs
        .iter()
        .filter(|(k, ..)| *k == Kind::Renamed)
        .map(|(_, r, a)| (r.owner.clone(), name(r), name(a)))
        .collect();
    let rewrite = |text: &str, owner: &str| -> String {
        let mut t = text.to_string();
        for (o, from, to) in &renames {
            if o == owner {
                t = replace_word(&t, from, to);
            }
        }
        t
    };
    let mut follows: Vec<Vec<Element>> = vec![Vec::new(); pairs.len()];
    let mut follower = |e: &Element| -> bool {
        for (n, (k, r, a)) in pairs.iter().enumerate() {
            if *k == Kind::Renamed && r.owner == e.owner {
                follows[n].push(e.clone());
                let _ = a;
                return true;
            }
        }
        false
    };
    let mut kept_changed = Vec::new();
    for (b, a) in changed {
        if !renames.is_empty()
            && rewrite(&b.text, &b.owner) == a.text
            && b.description.as_deref().map(|d| rewrite(d, &b.owner)) == a.description
            && follower(&a)
        {
            continue;
        }
        kept_changed.push((b, a));
    }
    // Removed and added elements that only follow a rename (a transition's
    // id contains its states' names).
    for slot in removed.iter_mut().filter(|_| !renames.is_empty()) {
        let Some(r) = slot.clone() else {
            continue;
        };
        let want = rewrite(&r.text, &r.owner);
        if let Some(j) = (0..added.len()).find(|&j| {
            added[j].as_ref().is_some_and(|a| {
                a.kind == r.kind
                    && a.owner == r.owner
                    && a.text == want
                    && r.description.as_deref().map(|d| rewrite(d, &r.owner)) == a.description
            })
        }) {
            let a = added[j].take().expect("found");
            if follower(&a) {
                *slot = None;
            } else {
                added[j] = Some(a);
            }
        }
    }
    let mut out = Vec::new();
    for e in added.into_iter().flatten() {
        out.push(Item {
            kind: Kind::Added,
            sentence: sentence(Kind::Added, None, Some(&e)),
            before: None,
            after: Some(e),
            follows: Vec::new(),
        });
    }
    for (b, a) in kept_changed {
        out.push(Item {
            kind: Kind::Changed,
            sentence: sentence(Kind::Changed, Some(&b), Some(&a)),
            before: Some(b),
            after: Some(a),
            follows: Vec::new(),
        });
    }
    for ((k, r, a), f) in pairs.into_iter().zip(follows) {
        let mut s = sentence(k, Some(&r), Some(&a));
        if !f.is_empty() {
            s += &format!(
                " ({} {} that mention{} it follow{})",
                f.len(),
                if f.len() == 1 { "element" } else { "elements" },
                if f.len() == 1 { "s" } else { "" },
                if f.len() == 1 { "s" } else { "" },
            );
        }
        out.push(Item {
            kind: k,
            sentence: s,
            before: Some(r),
            after: Some(a),
            follows: f,
        });
    }
    for e in removed.into_iter().flatten() {
        out.push(Item {
            kind: Kind::Removed,
            sentence: sentence(Kind::Removed, Some(&e), None),
            before: Some(e),
            after: None,
            follows: Vec::new(),
        });
    }
    Ok(out)
}

/// `text` with the word (or words) `from` replaced by `to`, on word
/// boundaries.
pub(crate) fn replace_word(text: &str, from: &str, to: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::new();
    let mut last = 0;
    for (i, _) in text.match_indices(from) {
        let e = i + from.len();
        if i < last {
            continue;
        }
        let bounded = (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && (e == b.len() || !b[e].is_ascii_alphanumeric());
        if bounded {
            out.push_str(&text[last..i]);
            out.push_str(to);
            last = e;
        }
    }
    out.push_str(&text[last..]);
    out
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
