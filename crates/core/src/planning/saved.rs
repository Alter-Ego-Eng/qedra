//! What an object that older firmware saved says to the new one (step 64b):
//! the structure the `c-embedded` cartridge gives each class, before and
//! after a change, field by field. The generated code saves nothing itself;
//! the firmware around it may keep the bytes of a structure and read them
//! back, and then an added field or a wider range moves the fields after it,
//! and a value put between others changes their numbers, in silence.
//!
//! Places are counted without the padding that a compiler puts before an
//! enumeration, whose size is the compiler's choice.

use std::collections::BTreeMap;

use qed_cartridge_api::bounded::{self, BoundedClass, Kind, words};
use qed_cartridge_api::{CartridgeError, targets};
use qed_model::ir::Model;
use qed_model::plan::{Difficulty, Legibility, Meeting, SavedObject};
use qed_model::target::StorageType;
use qed_model::tuml::ElementKind;
use qed_review::Comparison;
use qed_review::changes::Kind as Change;

/// A member of the structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Member {
    /// The attribute, or the state machine, whatever its name.
    pub id: String,
    pub name: String,
    /// The type of the value, or of each element of a list.
    pub of: String,
    /// The bytes before it, without padding, and, for an enumeration, how
    /// many others are before it too.
    pub place: (i64, usize),
}

/// A field of the model: one member, or two for a list and its count.
struct Field {
    name: String,
    members: Vec<Member>,
    range: Option<(i64, i64)>,
    capacity: Option<i64>,
    unit: Option<String>,
    /// The identifiers of the values it may have, by their numbers.
    numbers: Vec<(String, String)>,
}

const STATE: &str = "the state";

/// The members of a class in the order of the generated structure: the widest
/// first, in the order of the model within a width, then the enumerations,
/// then the state.
pub(super) fn layout(model: &Model, c: &BoundedClass<'_>) -> Vec<Member> {
    // The width in bytes: none for an enumeration.
    let mut all: Vec<(Option<i64>, i64, Member)> = Vec::new();
    for v in &c.values {
        let (width, of) = match &v.kind {
            Kind::IntKind { range } => stored(targets::choose(targets::c(), range)),
            Kind::BoolKind => (Some(1), "bool".to_string()),
            Kind::EnumKind { enumeration } => (None, enumeration.clone()),
        };
        let member = |id: String, of: String| Member {
            id,
            name: words(&v.attr.name),
            of,
            place: (0, 0),
        };
        let id = v.attr.id.clone();
        all.push((width, v.capacity.unwrap_or(1), member(id.clone(), of)));
        if let Some(most) = v.capacity {
            let range = bounded::Range { min: 0, max: most };
            let (width, of) = stored(targets::choose(targets::c(), &range));
            all.push((width, 1, member(format!("{id}#count"), of)));
        }
    }
    all.sort_by_key(|(width, ..)| std::cmp::Reverse(width.unwrap_or(0)));
    if let Some(m) = c.machine {
        let state = Member {
            id: STATE.into(),
            name: words(&m.name).trim_start().to_string(),
            of: STATE.into(),
            place: (0, 0),
        };
        all.push((None, 1, state));
    }
    debug_assert!(model.classes.iter().any(|x| x.id == c.class.id));
    let (mut bytes, mut others) = (0, 0);
    all.into_iter()
        .map(|(width, count, mut m)| {
            m.place = (bytes, others);
            match width {
                Some(w) => bytes += w * count,
                None => others += usize::try_from(count).unwrap_or(usize::MAX),
            }
            m
        })
        .collect()
}

fn stored(t: Option<&StorageType>) -> (Option<i64>, String) {
    // The view has refused a range that no type holds.
    t.map_or((Some(4), String::new()), |t| {
        (Some(t.bits / 8), t.name.clone())
    })
}

fn fields(model: &Model, c: &BoundedClass<'_>) -> Vec<Field> {
    let members = layout(model, c);
    let of = |id: &str| -> Vec<Member> {
        let count = format!("{id}#count");
        let mine = |m: &&Member| m.id == id || m.id == count;
        members.iter().filter(mine).cloned().collect()
    };
    let mut out: Vec<Field> = Vec::new();
    for v in &c.values {
        out.push(Field {
            name: words(&v.attr.name),
            members: of(&v.attr.id),
            range: bounded::range(&v.kind).map(|r| (r.min, r.max)),
            capacity: v.capacity,
            unit: v.attr.unit.as_ref().map(|u| u.name.clone()),
            numbers: match &v.kind {
                Kind::EnumKind { enumeration } => (model.enums.iter())
                    .filter(|e| e.id == *enumeration)
                    .flat_map(|e| &e.literals)
                    .map(|l| (l.id.clone(), l.name.clone()))
                    .collect(),
                _ => Vec::new(),
            },
        });
    }
    if let Some(m) = c.machine {
        out.push(Field {
            name: words(&m.name).trim_start().to_string(),
            members: of(STATE),
            range: None,
            capacity: None,
            unit: None,
            numbers: (m.states.iter())
                .map(|s| (s.id.clone(), s.name.clone()))
                .collect(),
        });
    }
    out
}

/// Each class of either state of the model, in the order of the new one.
pub(super) fn saved(c: &Comparison<'_>) -> Result<Vec<SavedObject>, CartridgeError> {
    let target = targets::c();
    // An element of both has one identifier in these two.
    let old = bounded::classes(&c.followed, target)?;
    let new = bounded::classes(c.new, target)?;
    // The names people know, where the change gives others.
    let before: BTreeMap<&str, &str> = (c.items.iter())
        .filter(|i| i.kind == Change::Renamed)
        .filter_map(|i| {
            Some((
                i.after.as_ref()?.id.as_str(),
                i.before.as_ref()?.id.as_str(),
            ))
        })
        .collect();
    let mut out = Vec::new();
    for b in &new {
        let id = b.class.id.as_str();
        let first = before.get(id).map(|n| (*n).to_string());
        let (legibility, differences) = match old.iter().find(|a| a.class.id == id) {
            None => (Legibility::Unsaved, Vec::new()),
            Some(a) => {
                let mut met = differences(&fields(&c.followed, a), &fields(c.new, b));
                rules(c, &b.class.name, &mut met);
                (legibility(&met), met)
            }
        };
        out.push(SavedObject {
            now: first.is_some().then(|| b.class.name.clone()),
            name: first.unwrap_or_else(|| b.class.name.clone()),
            legibility,
            differences,
        });
    }
    for a in &old {
        if !new.iter().any(|b| b.class.id == a.class.id) {
            out.push(SavedObject {
                name: a.class.name.clone(),
                now: None,
                legibility: Legibility::Abandoned,
                differences: Vec::new(),
            });
        }
    }
    Ok(out)
}

/// A rule that is new, or another one: what was saved may break it.
fn rules(c: &Comparison<'_>, class: &str, met: &mut Vec<Meeting>) {
    for i in &c.items {
        let e = i.element();
        let kinds = matches!(i.kind, Change::Added | Change::Changed);
        if kinds && e.kind == ElementKind::Rule && e.owner == class {
            let about = qed_review::changes::name(e);
            met.push(meet(Difficulty::RuleOther, about.trim_matches('"')));
        }
    }
}

fn legibility(met: &[Meeting]) -> Legibility {
    let harmless = |m: &Meeting| m.difficulty == Difficulty::ValueUnheard;
    let allowed = |m: &Meeting| {
        matches!(
            m.difficulty,
            Difficulty::LimitsNarrower | Difficulty::ValueRefused | Difficulty::RuleOther
        )
    };
    match () {
        () if met.iter().all(harmless) => Legibility::Legible,
        () if met.iter().all(|m| harmless(m) || allowed(m)) => Legibility::Restricted,
        () => Legibility::Misread,
    }
}

fn meet(difficulty: Difficulty, about: &str) -> Meeting {
    Meeting {
        difficulty,
        about: about.to_string(),
        old: None,
        new: None,
    }
}

fn becomes(difficulty: Difficulty, about: &str, old: String, new: String) -> Meeting {
    // Two that are told alike differ in what is not told.
    let told = old != new;
    Meeting {
        old: told.then_some(old),
        new: told.then_some(new),
        ..meet(difficulty, about)
    }
}

fn differences(old: &[Field], new: &[Field]) -> Vec<Meeting> {
    let same = |a: &Field, b: &Field| a.members[0].id == b.members[0].id;
    let mut out = Vec::new();
    for b in new {
        match old.iter().find(|a| same(a, b)) {
            None => out.push(meet(Difficulty::FieldNeeded, &b.name)),
            Some(a) => field(a, b, &mut out),
        }
    }
    for a in old {
        if !new.iter().any(|b| same(a, b)) {
            out.push(meet(Difficulty::FieldGone, &a.name));
        }
    }
    out
}

fn field(a: &Field, b: &Field, out: &mut Vec<Meeting>) {
    let types = |f: &Field| -> Vec<String> { f.members.iter().map(|m| m.of.clone()).collect() };
    if types(a) != types(b) {
        let (x, y) = (&a.members[0].of, &b.members[0].of);
        out.push(becomes(
            Difficulty::TypeOther,
            &b.name,
            x.clone(),
            y.clone(),
        ));
        return;
    }
    let places = |f: &Field| -> Vec<(i64, usize)> { f.members.iter().map(|m| m.place).collect() };
    if places(a) != places(b) {
        // Where an enumeration is depends on the compiler.
        let told = |f: &Field| match f.numbers.is_empty() {
            true => format!("byte {}", f.members[0].place.0),
            false => String::new(),
        };
        out.push(becomes(Difficulty::PlaceOther, &b.name, told(a), told(b)));
    }
    if a.unit != b.unit {
        let told = |f: &Field| f.unit.clone().unwrap_or_else(|| "no unit".into());
        out.push(becomes(Difficulty::UnitOther, &b.name, told(a), told(b)));
    }
    if let (Some(x), Some(y)) = (a.range, b.range)
        && (y.0 > x.0 || y.1 < x.1)
    {
        let told = |r: (i64, i64)| format!("from {} to {}", r.0, r.1);
        out.push(becomes(
            Difficulty::LimitsNarrower,
            &b.name,
            told(x),
            told(y),
        ));
    }
    if let (Some(x), Some(y)) = (a.capacity, b.capacity)
        && y < x
    {
        let told = |n: i64| format!("at most {n}");
        out.push(becomes(
            Difficulty::LimitsNarrower,
            &b.name,
            told(x),
            told(y),
        ));
    }
    for (n, (id, name)) in a.numbers.iter().enumerate() {
        let about = |name: &str| format!("{name} of {}", b.name);
        match b.numbers.iter().position(|(x, _)| x == id) {
            None => out.push(meet(Difficulty::ValueRefused, &about(name))),
            Some(m) if m != n => out.push(becomes(
                Difficulty::NumberOther,
                &about(&b.numbers[m].1),
                n.to_string(),
                m.to_string(),
            )),
            Some(_) => {}
        }
    }
    for (id, name) in &b.numbers {
        if !a.numbers.iter().any(|(x, _)| x == id) {
            let about = format!("{name} of {}", b.name);
            out.push(meet(Difficulty::ValueUnheard, &about));
        }
    }
}

#[cfg(test)]
mod tests;
