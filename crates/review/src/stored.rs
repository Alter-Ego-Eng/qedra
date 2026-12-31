//! What becomes of what is stored when a model changes (step 64b): for each
//! class, attribute, state, association end and value of an enumeration, one
//! fate, from the two models alone. Whether a value that is stored now is
//! lost or no longer fits depends on the data, which qed does not see: such
//! an element is `Doubtful`.

use std::collections::{BTreeMap, BTreeSet};

use qed_model::ir::{Attribute, Class, Model, Multiplicity, Range, Sensitivity, State};
use qed_model::plan::{Fate, StoredElement};
use qed_model::tuml::{self, Element, ElementKind, PrintError};

use crate::changes::{Comparison, Kind, name};
use crate::data::kind;

/// Every stored element of either state: those that lose most first, then in
/// the order of the models.
pub fn stored(c: &Comparison<'_>) -> Result<Vec<StoredElement>, PrintError> {
    // An element of both has one identifier in these two.
    let (old, new) = (&c.followed, c.new);
    let before = tuml::elements(old)?;
    let after = tuml::elements(new)?;
    let was: BTreeMap<&str, &Element> = before.iter().map(|e| (e.id.as_str(), e)).collect();
    let will: BTreeMap<&str, &Element> = after.iter().map(|e| (e.id.as_str(), e)).collect();
    // The names people know, where the change gives others.
    let renamed: BTreeMap<&str, &Element> = (c.items.iter())
        .filter(|i| i.kind == Kind::Renamed)
        .filter_map(|i| Some((i.after.as_ref()?.id.as_str(), i.before.as_ref()?)))
        .collect();
    let sides = Sides { old, new, c };
    let mut out = Vec::new();
    for e in after
        .iter()
        .chain(before.iter().filter(|e| !will.contains_key(e.id.as_str())))
    {
        let (a, b) = (was.get(e.id.as_str()), will.get(e.id.as_str()));
        let Some(fate) = sides.fate(e, a.is_some(), b.is_some()) else {
            continue;
        };
        let first = renamed.get(e.id.as_str()).copied();
        let fate = match (first, e.kind) {
            // A state and a value of an enumeration are stored by their name.
            (Some(_), ElementKind::State | ElementKind::Literal) => worst(fate, Fate::Transformed),
            (Some(_), _) if fate == Fate::Kept => Fate::Relabelled,
            _ => fate,
        };
        let differs = matches!(fate, Fate::Transformed | Fate::Doubtful);
        let (x, y) = (a.map(|e| allowed(e)), b.map(|e| allowed(e)));
        let told = differs && x != y;
        let part = !e.owner.is_empty() && e.owner != e.id;
        out.push(StoredElement {
            name: plain(first.unwrap_or(e)),
            owner: part.then(|| first.unwrap_or(e).owner.clone()),
            kind: kind(e.kind),
            now: first.map(|_| plain(e)),
            fate,
            old: x.filter(|_| told),
            new: y.filter(|_| told),
        });
    }
    out.sort_by_key(|s| rank(&s.fate));
    Ok(out)
}

/// What loses most comes first.
fn rank(f: &Fate) -> u8 {
    match f {
        Fate::Dropped => 0,
        Fate::Unfilled => 1,
        Fate::Transformed => 2,
        Fate::Doubtful => 3,
        Fate::Relabelled => 4,
        Fate::Created => 5,
        Fate::Kept => 6,
    }
}

fn plain(e: &Element) -> String {
    name(e).trim_matches('"').to_string()
}

/// What its line says it may hold: `integer from 0 to 9`.
fn allowed(e: &Element) -> String {
    let line = e.text.split_once(": ").map_or(e.text.as_str(), |(_, t)| t);
    line.to_string()
}

struct Sides<'c, 'm> {
    old: &'c Model,
    new: &'c Model,
    c: &'c Comparison<'m>,
}

impl Sides<'_, '_> {
    /// None: nothing is stored of it.
    fn fate(&self, e: &Element, was: bool, will: bool) -> Option<Fate> {
        let id = e.id.as_str();
        Some(match e.kind {
            ElementKind::Class => match (class(self.old, id), class(self.new, id)) {
                (Some(a), Some(b)) => self.of_class(a, b),
                (None, _) => Fate::Created,
                (_, None) => Fate::Dropped,
            },
            ElementKind::Attribute => {
                match (attribute(self.old, id), attribute(self.new, id)) {
                    (Some((_, a)), Some((_, b))) => of_attribute(a, b),
                    // Of a class that is new too, nothing is stored yet.
                    (None, Some((owner, b))) => {
                        let needed = b.multiplicity.lower > 0 && b.initial.is_none();
                        match needed && class(self.old, &owner.id).is_some() {
                            true => Fate::Unfilled,
                            false => Fate::Created,
                        }
                    }
                    (_, None) => Fate::Dropped,
                }
            }
            ElementKind::End => {
                match (end(self.old, id), end(self.new, id)) {
                    (Some(a), Some(b)) => of_count(a, b),
                    // An end that must be there, between objects that are.
                    (None, Some(m)) if m.lower > 0 && self.between_old(e) => Fate::Unfilled,
                    (None, _) => Fate::Created,
                    (_, None) => Fate::Dropped,
                }
            }
            // An object is stored in an innermost state only.
            ElementKind::State => match (state(self.old, id), state(self.new, id)) {
                (Some(a), _) if a.inner_initial.is_some() => return None,
                // Its objects must be put in another state, unless the
                // class goes too, or no longer has states.
                (Some(_), None) => match self.has_states(e) {
                    true => Fate::Transformed,
                    false => Fate::Dropped,
                },
                (Some(_), Some(b)) if b.inner_initial.is_some() => Fate::Transformed,
                (Some(_), Some(_)) => Fate::Kept,
                (None, Some(b)) if b.inner_initial.is_some() => return None,
                (None, _) => Fate::Created,
            },
            // A stored value of the enumeration that is no longer one.
            ElementKind::Literal => match (was, will) {
                (true, true) => Fate::Kept,
                (false, _) => Fate::Created,
                (_, false) => match self.new.enums.iter().any(|x| x.name == e.owner) {
                    true => Fate::Doubtful,
                    false => Fate::Dropped,
                },
            },
            _ => return None,
        })
    }

    fn of_class(&self, a: &Class, b: &Class) -> Fate {
        // What it takes from another class is stored with it.
        if a.superclass != b.superclass || a.r#abstract != b.r#abstract {
            return Fate::Transformed;
        }
        // A rule that is new, or another one: an object may break it.
        let rules = (self.c.items.iter()).any(|i| {
            let e = i.element();
            let kinds = matches!(i.kind, Kind::Added | Kind::Changed);
            e.kind == ElementKind::Rule && kinds && e.owner == b.name
        });
        match rules {
            true => Fate::Doubtful,
            false => Fate::Kept,
        }
    }

    /// Whether the class of a state that is gone still has states.
    fn has_states(&self, e: &Element) -> bool {
        self.new
            .classes
            .iter()
            .any(|c| c.name == e.owner && c.statemachine.is_some())
    }

    /// Whether the objects at the other end, which have it, were there before.
    fn between_old(&self, e: &Element) -> bool {
        let old: BTreeSet<&str> = self.old.classes.iter().map(|c| c.id.as_str()).collect();
        (self.new.associations.iter())
            .filter(|a| a.ends.iter().any(|x| x.id == e.id))
            .flat_map(|a| &a.ends)
            .filter(|x| x.id != e.id)
            .any(|x| old.contains(x.participant.as_str()))
    }
}

fn class<'m>(m: &'m Model, id: &str) -> Option<&'m Class> {
    m.classes.iter().find(|c| c.id == id)
}

fn attribute<'m>(m: &'m Model, id: &str) -> Option<(&'m Class, &'m Attribute)> {
    let all = m
        .classes
        .iter()
        .flat_map(|c| c.attrs.iter().map(move |a| (c, a)));
    all.into_iter().find(|(_, a)| a.id == id)
}

fn end<'m>(m: &'m Model, id: &str) -> Option<&'m Multiplicity> {
    let mut ends = m.associations.iter().flat_map(|a| &a.ends);
    ends.find(|e| e.id == id).map(|e| &e.multiplicity)
}

fn state<'m>(m: &'m Model, id: &str) -> Option<&'m State> {
    let machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
    machines.flat_map(|s| &s.states).find(|s| s.id == id)
}

/// The more serious of two.
fn worst(a: Fate, b: Fate) -> Fate {
    if rank(&a) <= rank(&b) { a } else { b }
}

fn of_attribute(a: &Attribute, b: &Attribute) -> Fate {
    // A value in another unit, or counted in another resolution, is another
    // number; one that becomes a secret, or is one no more, is kept otherwise.
    let secret = |x: &Attribute| x.sensitivity == Some(Sensitivity::Secret);
    if a.r#type != b.r#type
        || a.kind != b.kind
        || a.unit != b.unit
        || a.decimals != b.decimals
        || secret(a) != secret(b)
    {
        return Fate::Transformed;
    }
    let longest = match (a.length, b.length) {
        (_, None) => false,
        (None, Some(_)) => true,
        (Some(x), Some(y)) => y < x,
    };
    let shortest = b.minimum_length.unwrap_or(0) > a.minimum_length.unwrap_or(0);
    let format = b.format.is_some() && a.format != b.format;
    let own = match longest || shortest || format || narrower(a.range.as_ref(), b.range.as_ref()) {
        true => Fate::Doubtful,
        false => Fate::Kept,
    };
    worst(own, of_count(&a.multiplicity, &b.multiplicity))
}

/// Whether a value that was allowed may not be.
pub(crate) fn narrower(a: Option<&Range>, b: Option<&Range>) -> bool {
    let (a, b) = match (a, b) {
        (_, None) => return false,
        (None, Some(_)) => return true,
        (Some(a), Some(b)) => (a, b),
    };
    let ((alo, ahi), (blo, bhi)) = (a.at_scale(9), b.at_scale(9));
    (b.has_min() && (!a.has_min() || blo > alo || blo == alo && b.min_excluded && !a.min_excluded))
        || (b.has_max()
            && (!a.has_max() || bhi < ahi || bhi == ahi && b.max_excluded && !a.max_excluded))
}

/// One value and several are stored in different ways.
fn of_count(a: &Multiplicity, b: &Multiplicity) -> Fate {
    let several = |m: &Multiplicity| m.upper != Some(1);
    if several(a) != several(b) {
        return Fate::Transformed;
    }
    let fewer = match (a.upper, b.upper) {
        (_, None) => false,
        (None, Some(_)) => true,
        (Some(x), Some(y)) => y < x,
    };
    match fewer || b.lower > a.lower {
        true => Fate::Doubtful,
        false => Fate::Kept,
    }
}

#[cfg(test)]
mod tests;
