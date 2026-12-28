//! Where the changed values of a record are written, in a text and in the same
//! record written anew: the new ones are put in the places of the old.

use serde_json::Value;

use super::read::Slot;

/// An attribute with a new value.
#[derive(Debug, Clone)]
pub(super) struct Changed {
    pub name: String,
    /// For a list that has as many items as before, those that differ: the others
    /// and what stands between them keep every byte.
    items: Option<Vec<usize>>,
}

impl Changed {
    pub fn of(name: &str, old: Option<&Value>, new: &Value) -> Changed {
        let items = match (old, new) {
            (Some(Value::Array(a)), Value::Array(b)) if a.len() == b.len() => {
                Some((0..a.len()).filter(|i| a[*i] != b[*i]).collect())
            }
            _ => None,
        };
        Changed {
            name: name.to_string(),
            items,
        }
    }
}

type Place = (usize, usize, String);

/// `text` with each place replaced, in their order.
pub(super) fn splice(text: &str, places: &[Place]) -> String {
    let added: usize = places.iter().map(|p| p.2.len()).sum();
    let mut out = String::with_capacity(text.len() + added);
    let mut at = 0;
    for (from, to, new) in places {
        out += &text[at..*from];
        out += new;
        at = *to;
    }
    out + &text[at..]
}

/// Where `name` is written: its values, or with `choice` the choices that hold
/// it.
fn slots<'s>(all: &'s [Slot], name: &'s str, choice: bool) -> impl Iterator<Item = &'s Slot> {
    all.iter()
        .filter(move |s| s.choice == choice && s.fields.iter().any(|f| f == name) && s.to > s.from)
}

/// The one place of `name`: from its first value to its last, or the smallest
/// choice.
fn place(all: &[Slot], name: &str, choice: bool) -> Option<(usize, usize)> {
    let mut of = slots(all, name, choice);
    if choice {
        return of.min_by_key(|s| s.to - s.from).map(|s| (s.from, s.to));
    }
    let first = of.next()?;
    Some(of.fold((first.from, first.to), |(from, to), s| {
        (from.min(s.from), to.max(s.to))
    }))
}

/// The places of `changed` in the slots of a text, replaced by what stands
/// at theirs in a text written anew: each value alone where it has a place in
/// both, or else, and always with `choice`, the smallest choice of the grammar
/// it is in.
pub(super) fn replacements(
    old: &[Slot],
    fresh: &str,
    new: &[Slot],
    changed: &[Changed],
    choice: bool,
) -> Option<Vec<Place>> {
    let mut out: Vec<Place> = Vec::new();
    let mut add = |(from, to): (usize, usize), (a, b): (usize, usize)| {
        let one = (from, to, fresh[a..b].to_string());
        if !out.contains(&one) {
            out.push(one);
        }
    };
    for Changed { name, items } in changed {
        if let (Some(items), false) = (items, choice) {
            let (a, b): (Vec<&Slot>, Vec<&Slot>) = (
                slots(old, name, false).collect(),
                slots(new, name, false).collect(),
            );
            if a.len() == b.len() && items.iter().all(|i| *i < a.len()) {
                for i in items {
                    add((a[*i].from, a[*i].to), (b[*i].from, b[*i].to));
                }
                continue;
            }
        }
        let value = match choice {
            true => None,
            false => place(old, name, false).zip(place(new, name, false)),
        };
        // One of several in one choice (a value, or the sign that it is
        // computed) may have no place of its own: the text is read back.
        if let Some((from, to)) =
            value.or_else(|| place(old, name, true).zip(place(new, name, true)))
        {
            add(from, to);
        }
    }
    if out.is_empty() {
        return None;
    }
    out.sort();
    out.windows(2).all(|w| w[0].1 <= w[1].0).then_some(out)
}

pub(super) fn replaced(
    text: &str,
    old: &[Slot],
    fresh: &str,
    new: &[Slot],
    changed: &[Changed],
    choice: bool,
) -> Option<String> {
    Some(splice(
        text,
        &replacements(old, fresh, new, changed, choice)?,
    ))
}
