//! Merging two changes of one model (roadmap step 61b): by element and
//! property, following renames, in the words of whoever wrote each part.
//!
//! How each property merges is read from the metamodel ([`shape`]). The
//! result does not depend on which side comes first, but for the names
//! `ours` and `theirs` in a conflict. Nothing is chosen between two
//! intentions: where both sides change one property differently, the
//! conflict is given with the base and both sides. Whether the merged model
//! holds is the gate's to say; [`Merge::model_with`] gives it the model with
//! only some of the changes, to find which break a rule together.

mod as_patch;
mod flat;
mod renames;
mod shape;
mod taken;
mod three;
mod weave;

use std::collections::{BTreeMap, BTreeSet};

pub use as_patch::as_patch;
pub use taken::{Take, Takes};

use crate::ir::Model;
use crate::library::Conflict;
use crate::rules::MergeRule;
use crate::tuml::cut::Cut;
use crate::tuml::names::words;
use crate::tuml::{apply_all_with, elements, locate, parse_with};
use flat::{Change, Flat, What, changes, flat, with};
use renames::Rename;
use three::{Clash, uses};
use weave::{Meaning, Side};

/// Why two changes could not be merged at all: a text that does not read, or
/// a fault.
pub type Error = String;

/// One of the three texts, read, with the renames of the others followed.
#[derive(Debug, Clone)]
struct Version {
    model: Model,
    text: String,
    flat: Flat,
}

/// A change of one side, as [`Merge::model_with`] takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// 0: ours, 1: theirs.
    pub side: usize,
    /// In a sentence: `changes the range of Order.quantity`.
    pub sentence: String,
    change: Change,
}

/// Two changes of one model, merged.
#[derive(Debug)]
pub struct Merge {
    /// The merged model; where a conflict is, as the base has it.
    pub model: Model,
    /// Its text; with conflicts, both sides of each declaration that has one
    /// stand between marks that no model reads.
    pub text: String,
    pub conflicts: Vec<Conflict>,
    /// What was followed or found alike, in sentences.
    pub notes: Vec<String>,
    /// What one side sets or bounds and the other reads.
    pub surprising: Vec<Conflict>,
    /// Every change of both sides.
    pub changes: Vec<Made>,
    base: Flat,
    sides: [Flat; 2],
}

fn text_error(e: impl std::fmt::Display) -> Error {
    e.to_string()
}

impl Version {
    fn read(text: &str, used: &[Model]) -> Result<Version, Error> {
        Version::of(parse_with(text, used).map_err(text_error)?, text.into())
    }

    fn of(model: Model, text: String) -> Result<Version, Error> {
        let flat = flat(&model).map_err(text_error)?;
        Ok(Version { model, text, flat })
    }

    /// With the element renamed, in the text as in the model.
    fn follow(&self, r: &Rename, used: &[Model]) -> Result<Version, Error> {
        let after = renames::follow(&self.model, r).map_err(text_error)?;
        let text = renames::in_text(&self.text, r, (&self.model, &after), used)
            .ok_or_else(|| format!("{} cannot be renamed to {} here", r.old, r.new))?;
        Version::of(parse_with(&text, used).map_err(text_error)?, text)
    }
}

/// The declarations of `base` a patch relies on, by identity: those of the
/// attributes, derived values, operations and states that what it adds or
/// changes reads. Its premises, as Semenov and Aksenov call them
/// (arXiv 2602.19231): if one is not so any more, the patch may not mean what
/// its author meant. None when the patch does not apply.
pub fn relied(base: &str, patch: &str, used: &[Model]) -> BTreeSet<String> {
    let find = || -> Option<BTreeSet<String>> {
        let was = flat(&parse_with(base, used).ok()?).ok()?;
        let (after, _) = apply_all_with(base, patch, used).ok()?;
        let is = flat(&after).ok()?;
        let read: BTreeSet<String> = is
            .iter()
            .filter(|(k, n)| was.get(*k) != Some(*n))
            .flat_map(|(_, n)| uses(n))
            .collect();
        let read: Vec<&String> = was
            .values()
            .filter(|n| {
                let kinds = ["Attribute", "Derived", "Operation", "State"];
                kinds.contains(&n.class.as_str()) && read.contains(&n.element)
            })
            .map(|n| &n.element)
            .collect();
        let cut = Cut::of(base).ok()?;
        let holds = |d| {
            let parts = locate::of(d);
            read.iter().any(|id| parts.contains_key(*id))
        };
        let all = cut.decls.iter().filter(|(d, ..)| holds(d));
        Some(all.map(|(_, k, _)| k.clone()).collect())
    };
    find().unwrap_or_default()
}

/// The elements renamed between two states of a model: each old name and the
/// new one.
pub fn renamed(before: &Model, after: &Model) -> Result<Vec<(String, String)>, Error> {
    let after = flat(after).map_err(text_error)?;
    let found = renames::all(before, &after).map_err(text_error)?;
    Ok(found.into_iter().map(|r| (r.old, r.new)).collect())
}

/// An element renamed between two states of a model.
#[derive(Debug, Clone)]
pub struct Renamed {
    pub old: String,
    pub new: String,
    /// The state before, with this rename and those found before it followed
    /// wherever they are named.
    pub model: Model,
}

/// The elements renamed between two states of a model, as a person is told
/// them: a merge follows more ([`renamed`]), such as a name whose description
/// changed too.
pub fn renames_told(before: &Model, after: &Model) -> Result<Vec<Renamed>, Error> {
    let after = flat(after).map_err(text_error)?;
    let found = renames::each(before, &after, true).map_err(text_error)?;
    let found = found.into_iter().map(|(r, model)| Renamed {
        old: r.old,
        new: r.new,
        model,
    });
    Ok(found.collect())
}

/// A property that an element of two states of a model has otherwise.
#[derive(Debug, Clone, PartialEq)]
pub struct Altered {
    /// The class of the metamodel the element is of.
    pub class: String,
    pub element: String,
    /// As the metamodel calls it.
    pub property: String,
    /// Whether it holds the identifiers of other elements.
    pub names: bool,
    pub before: serde_json::Value,
    pub after: serde_json::Value,
}

/// Every property that differs between two states of a model, of the elements
/// both have: those the metamodel gives them, so that none is forgotten.
pub fn altered(before: &Model, after: &Model) -> Result<Vec<Altered>, Error> {
    let (b, a) = (
        flat(before).map_err(text_error)?,
        flat(after).map_err(text_error)?,
    );
    let of = changes(&b, &a).into_iter().filter_map(|c| match c.what {
        What::Property(property) => Some(Altered {
            class: a[&c.key].class.clone(),
            element: a[&c.key].element.clone(),
            before: b[&c.key].properties[&property].clone(),
            after: a[&c.key].properties[&property].clone(),
            names: matches!(
                shape::references()[&a[&c.key].class].get(&property),
                Some(shape::Holds::Id { .. })
            ),
            property,
        }),
        _ => None,
    });
    Ok(of.collect())
}

/// Merge `ours` and `theirs`, both changed from `base`. `used` are the
/// models the texts use.
pub fn merge(base: &str, ours: &str, theirs: &str, used: &[Model]) -> Result<Merge, Error> {
    merge_taking(base, ours, theirs, used, &Takes::new())
}

/// [`merge`], with what was decided about conflicts, by element.
pub fn merge_taking(
    base: &str,
    ours: &str,
    theirs: &str,
    used: &[Model],
    takes: &Takes,
) -> Result<Merge, Error> {
    // One side changed nothing, or both did the same: the text is the other's
    // as it stands, the layout too.
    let whole = if theirs == base || ours == theirs {
        Some(ours)
    } else if ours == base {
        Some(theirs)
    } else {
        None
    };
    let read = |what: &str, t: &str| Version::read(t, used).map_err(|e| format!("{what}: {e}"));
    let was = read("the base", base)?;
    let first = [read("ours", ours)?, read("theirs", theirs)?];
    let mut notes = Vec::new();
    let Followed {
        versions,
        clashes,
        shown,
        mut decided,
    } = followed(&was, &first, used, takes, &mut notes)?;
    let [b, o, t] = &versions;
    let mut sides = [o.flat.clone(), t.flat.clone()];
    let [so, st] = &mut sides;
    decided.extend(taken::decide(&b.flat, [so, st], takes));
    for element in takes.keys() {
        if !decided.contains(element) {
            return Err(format!("nothing to decide about {element}, or not so"));
        }
    }
    let [so, st] = &sides;
    let mut done = three::merge(&b.flat, so, st);
    done.clashes.extend(clashes);
    done.clashes
        .sort_by(|a, b| (&a.key, &a.property).cmp(&(&b.key, &b.property)));
    for (key, property) in &done.same {
        let n = [b, o].iter().find_map(|v| v.flat.get(key));
        let Some(n) = n else { continue };
        notes.push(match property {
            Some(p) => format!("both change the {} of {} alike", words(p), n.element),
            None if b.flat.contains_key(key) => format!("both remove {}", n.element),
            None => format!("both add the same {}", n.element),
        });
    }
    let mut made = Vec::new();
    for (side, f) in sides.iter().enumerate() {
        for change in changes(&b.flat, f) {
            made.push(Made {
                side,
                sentence: sentence(&b.flat, f, &change),
                change,
            });
        }
    }
    let model = flat::model(&done.flat).map_err(text_error)?;
    let conflicts: Vec<Conflict> = {
        let said = versions.each_ref().map(|v| spoken(&v.model));
        let all = done.clashes.iter();
        all.map(|c| conflict(c, &versions, &said)).collect()
    };
    let surprising = if conflicts.is_empty() {
        surprising(&b.flat, &sides, &made)
    } else {
        Vec::new()
    };
    let text = {
        let cuts = versions.each_ref().map(|v| Cut::of(&v.text));
        let [Ok(cb), Ok(co), Ok(ct)] = &cuts else {
            return Err("a text that reads cannot be cut".into());
        };
        let meanings = versions.each_ref().map(|v| Meaning::of(&v.model));
        let [Some(mb), Some(mo), Some(mt)] = meanings else {
            return Err("a model cannot be printed".into());
        };
        let sides = [(mb, cb), (mo, co), (mt, ct)].map(|(meaning, cut)| Side { meaning, cut });
        let open = declarations(&conflicts, [cb, co, ct]);
        let meaning = Meaning::of(&model).ok_or("the merged model cannot be printed")?;
        weave::text(&meaning, sides.each_ref(), &open, &shown, used)
            .ok_or("the merged model cannot be written")?
    };
    let text = whole.map_or(text, str::to_string);
    // The text is the model: what follows from it (a default length) is
    // read again.
    let model = match conflicts.is_empty() {
        true => parse_with(&text, used).map_err(text_error)?,
        false => model,
    };
    notes.sort();
    notes.dedup();
    Ok(Merge {
        model,
        text,
        conflicts,
        notes,
        surprising,
        changes: made,
        base: b.flat.clone(),
        sides,
    })
}

impl Merge {
    /// The merged model with only the changes given, by their places in
    /// `changes`; `None` when these cannot be held together or have no model.
    pub fn model_with(&self, chosen: &[usize]) -> Option<Model> {
        let side = |s: usize| {
            let of: Vec<Change> = chosen
                .iter()
                .map(|i| &self.changes[*i])
                .filter(|m| m.side == s)
                .map(|m| m.change.clone())
                .collect();
            with(&self.base, &self.sides[s], &of)
        };
        let done = three::merge(&self.base, &side(0), &side(1));
        if !done.clashes.is_empty() {
            return None;
        }
        flat::model(&done.flat).ok()
    }
}

/// The three versions with the renames of both sides followed in each, so
/// that an element has one id in all.
struct Followed {
    versions: [Version; 3],
    /// Renames that clash. Such an element has its name of the base in all
    /// three, so that nothing that names it seems changed.
    clashes: Vec<Clash>,
    /// The declarations of ours and of theirs as they are to be shown, with
    /// the names their side gave, by what they are called in the versions.
    shown: [BTreeMap<String, String>; 2],
    /// The elements whose name was decided about.
    decided: Vec<String>,
}

fn followed(
    was: &Version,
    sides: &[Version; 2],
    used: &[Model],
    takes: &Takes,
    notes: &mut Vec<String>,
) -> Result<Followed, Error> {
    let found = |s: &Version| renames::all(&was.model, &s.flat);
    let mut all = [
        found(&sides[0]).map_err(text_error)?,
        found(&sides[1]).map_err(text_error)?,
    ];
    let mut clashes: Vec<Clash> = Vec::new();
    // Two names for one element, a name taken, or the element removed.
    let mut decided = Vec::new();
    let mut skip: [Vec<Rename>; 2] = [Vec::new(), Vec::new()];
    for (i, own) in all.iter().enumerate() {
        let (other, others) = (&sides[1 - i], &all[1 - i]);
        for r in own {
            let clash = |rule, id: &str, property: Option<&str>, theirs: Option<String>| {
                let mut names = [Some(r.old.clone()), Some(r.new.clone()), theirs];
                if i == 1 {
                    names.swap(1, 2);
                }
                Clash {
                    rule,
                    key: format!("{} {id}", r.class),
                    property: property.map(str::to_string),
                    dependents: Vec::new(),
                    names: Some(names),
                }
            };
            let found = if others.contains(r) {
                notes.push(format!("both rename {} to {}", r.old, r.new));
                continue;
            } else if let Some(x) = others.iter().find(|x| x.old == r.old) {
                match takes.get(&r.old) {
                    Some(t) if *t == [Take::Ours, Take::Theirs][i] => {
                        decided.push(r.old.clone());
                        notes.push(format!("{} is renamed to {}: decided", r.old, r.new));
                        continue;
                    }
                    Some(Take::Ours | Take::Theirs) => {
                        skip[i].push(r.clone());
                        continue;
                    }
                    _ => {}
                }
                clash(
                    MergeRule::MProperty,
                    &r.old,
                    Some("name"),
                    Some(x.new.clone()),
                )
            } else if renames::takes(&other.flat, &r.new) {
                clash(MergeRule::MName, &r.new, None, Some(r.new.clone()))
            } else if renames::takes(&was.flat, &r.old) && !renames::takes(&other.flat, &r.old) {
                clash(MergeRule::MRemoved, &r.old, None, None)
            } else {
                notes.push(format!("{} is renamed to {}: followed", r.old, r.new));
                continue;
            };
            if !clashes.contains(&found) {
                clashes.push(found);
            }
            skip[i].push(r.clone());
        }
    }
    let shared: Vec<Rename> = all[0]
        .iter()
        .filter(|r| all[1].contains(r))
        .cloned()
        .collect();
    let mut base = was.clone();
    for r in &shared {
        base = base.follow(r, used)?;
    }
    let mut now = sides.clone();
    for i in [0, 1] {
        for r in skip[i].iter().rev() {
            now[i] = now[i].follow(&renames::undone(r), used)?;
        }
        all[i].retain(|r| !shared.contains(r) && !skip[i].contains(r));
        // What follows a name given up is named after the old one.
        for r in &mut all[i] {
            for s in skip[i].iter().rev() {
                *r = through(r, std::slice::from_ref(&renames::undone(s)));
            }
        }
    }
    let [mut o, mut t] = now;
    for r in &all[0] {
        base = base.follow(r, used)?;
        t = t.follow(&through(r, &all[1]), used)?;
    }
    for r in &all[1] {
        let r = through(r, &all[0]);
        base = base.follow(&r, used)?;
        o = o.follow(&r, used)?;
    }
    let shown = [
        shown(&o, &skip[0], &all[1], used)?,
        shown(&t, &skip[1], &all[0], used)?,
    ];
    Ok(Followed {
        versions: [base, o, t],
        clashes,
        shown,
        decided,
    })
}

/// A rename in a model where `others` are followed already.
fn through(r: &Rename, others: &[Rename]) -> Rename {
    let mut r = r.clone();
    for x in others {
        r.old = renames::moved(&r.old, x);
        r.new = renames::moved(&r.new, x);
    }
    r
}

/// The declarations of a side with the names it gave that clash.
fn shown(
    v: &Version,
    skipped: &[Rename],
    others: &[Rename],
    used: &[Model],
) -> Result<BTreeMap<String, String>, Error> {
    let mut own = v.clone();
    for r in skipped {
        own = own.follow(&through(r, others), used)?;
    }
    let (names, texts) = (Cut::of(&v.text), Cut::of(&own.text));
    let (names, texts) = (names.map_err(text_error)?, texts.map_err(text_error)?);
    // Following a rename changes words, never the order of declarations.
    let both = names.decls.into_iter().zip(texts.decls);
    Ok(both.map(|((_, k, _), (_, _, t))| (k, t)).collect())
}

/// The word for a class of the metamodel, as people say it.
fn kind(class: &str) -> String {
    match class {
        "Enum" => "enumeration".into(),
        "EnumLiteral" => "value".into(),
        "Invariant" => "rule".into(),
        "Derived" => "derived value".into(),
        "StateMachine" => "state machine".into(),
        "AssociationEnd" => "end".into(),
        "TextFormat" => "kind of text".into(),
        "CodeElement" => "element defined in code".into(),
        "Slot" => "value".into(),
        other => words(other).trim().to_string(),
    }
}

/// A property as people say it.
pub fn property(p: &str) -> String {
    match p {
        "expr" => "condition".into(),
        "initial" => "initial value".into(),
        "effect" => "effects".into(),
        "textMaximum" => "most characters of a text".into(),
        "attrs" => "attributes".into(),
        "invariants" => "rules".into(),
        "statemachine" => "state machine".into(),
        "enums" => "enumerations".into(),
        "params" => "parameters".into(),
        "guard" => "condition".into(),
        other => words(other),
    }
}

fn sentence(base: &Flat, side: &Flat, c: &Change) -> String {
    let n = side.get(&c.key).or_else(|| base.get(&c.key));
    let (what, element) = n.map_or_else(Default::default, |n| (kind(&n.class), n.element.clone()));
    match &c.what {
        What::Added => format!("adds the {what} {element}"),
        What::Removed => format!("removes the {what} {element}"),
        What::Property(p) => format!("changes the {} of {element}", property(p)),
        What::Order(p) => format!("reorders the {} of {element}", property(p)),
    }
}

/// Each element as the language writes it, with its description, by name.
fn spoken(model: &Model) -> BTreeMap<String, (String, Option<String>)> {
    let all = elements(model).unwrap_or_default().into_iter();
    all.map(|e| (e.id, (e.text, e.description))).collect()
}

fn conflict(
    c: &Clash,
    versions: &[Version; 3],
    said: &[BTreeMap<String, (String, Option<String>)>; 3],
) -> Conflict {
    let node = |v: &Version| {
        v.flat
            .get(&c.key)
            .map(|n| (kind(&n.class), n.element.clone()))
    };
    let (what, element) = versions
        .iter()
        .find_map(node)
        .unwrap_or_else(|| ("element".into(), c.key.clone()));
    let of = |i: usize| {
        if let Some(names) = &c.names {
            return names[i].clone();
        }
        versions[i].flat.get(&c.key)?;
        let (text, description) = said[i].get(&element)?;
        Some(match (c.property.as_deref(), description) {
            (Some("description"), d) => d.clone().unwrap_or_default(),
            _ => text.clone(),
        })
    };
    let dependents: Vec<String> = c
        .dependents
        .iter()
        .filter_map(|k| versions[1..].iter().find_map(|v| v.flat.get(k)))
        .map(|n| n.element.clone())
        .collect();
    let the = |p: &str| property(p);
    let sentence = match (&c.rule, &c.property) {
        (MergeRule::MProperty, Some(p)) => {
            format!(
                "both change the {} of the {what} {element}, differently",
                the(p)
            )
        }
        (MergeRule::MOrder, Some(p)) => {
            format!(
                "both reorder the {} of the {what} {element}, differently",
                the(p)
            )
        }
        (MergeRule::MName, _) => {
            format!("both give the name {element} to a {what}, and they differ")
        }
        (MergeRule::MRemoved, _) if !dependents.is_empty() => format!(
            "one removes the {what} {element}, and the other uses it: {}",
            dependents.join(", ")
        ),
        (MergeRule::MRemoved, _) => {
            format!("one removes the {what} {element}, and the other changes it")
        }
        _ => format!("both change the {what} {element}"),
    };
    Conflict {
        rule: c.rule.code(),
        element: element.clone(),
        property: c.property.clone(),
        sentence,
        base: of(0),
        ours: of(1),
        theirs: of(2),
        dependents,
        changes: Vec::new(),
        candidates: Vec::new(),
    }
}

/// The declarations the conflicts are in, by identity: the ones that declare
/// the element, or what uses it.
fn declarations(conflicts: &[Conflict], cuts: [&Cut; 3]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for c in conflicts {
        let named = std::iter::once(&c.element).chain(&c.dependents);
        for name in named {
            for (decl, key, _) in cuts.iter().flat_map(|c| &c.decls) {
                if locate::of(decl).contains_key(name) {
                    out.insert(key.clone());
                }
            }
        }
    }
    out
}

/// Whether a property only says something, and changes nothing that holds.
pub fn said(p: &str) -> bool {
    matches!(p, "description" | "synonyms" | "readings")
}

/// Changes of the two sides that meet without a conflict: one changes an
/// element that the other's change reads, or sets one it reads.
fn surprising(base: &Flat, sides: &[Flat; 2], made: &[Made]) -> Vec<Conflict> {
    // The elements each side changed in what they mean, with what each did.
    let touched: [BTreeMap<String, &str>; 2] = [0, 1].map(|s| {
        let mut out = BTreeMap::new();
        for m in made.iter().filter(|m| m.side == s) {
            let keys = match &m.change.what {
                What::Property(p) if said(p) => continue,
                What::Order(_) | What::Removed => continue,
                What::Added => flat::subtree(&sides[s], &m.change.key),
                What::Property(_) => vec![m.change.key.clone()],
            };
            for k in keys {
                // Both did the same.
                if sides[0].get(&k) == sides[1].get(&k) {
                    continue;
                }
                out.entry(k).or_insert(m.sentence.as_str());
            }
        }
        out
    });
    let mut out: Vec<Conflict> = Vec::new();
    for (s, t) in [(0, 1), (1, 0)] {
        // What this side bounds, or sets in an effect.
        let mut bounds: BTreeMap<String, &str> = BTreeMap::new();
        for (k, what) in &touched[s] {
            let n = &sides[s][k];
            if base.contains_key(k)
                && matches!(n.class.as_str(), "Attribute" | "Derived" | "Operation")
            {
                bounds.insert(n.element.clone(), what);
            }
            for id in sets(n) {
                bounds.entry(id).or_insert(what);
            }
        }
        for (k, reads) in &touched[t] {
            let n = &sides[t][k];
            let set = sets(n);
            for id in uses(n) {
                let Some(what) = bounds.get(&id).filter(|_| !set.contains(&id)) else {
                    continue;
                };
                out.push(Conflict {
                    rule: MergeRule::MSurprising.code(),
                    element: id.clone(),
                    property: None,
                    sentence: format!(
                        "one {what}; the other {reads}, and {} reads {id}",
                        n.element
                    ),
                    base: None,
                    ours: None,
                    theirs: None,
                    dependents: vec![n.element.clone()],
                    changes: vec![(*what).to_string(), (*reads).to_string()],
                    candidates: Vec::new(),
                });
            }
        }
    }
    out.sort_by(|a, b| (&a.element, &a.sentence).cmp(&(&b.element, &b.sentence)));
    out.dedup();
    out
}

/// The attributes an element's effects set.
fn sets(n: &flat::Node) -> BTreeSet<String> {
    let lists = ["effect", "updates", "calls"].iter();
    lists
        .filter_map(|p| n.properties.get(*p)?.as_array())
        .flatten()
        .filter_map(|v| v.get("target")?.as_str().map(str::to_string))
        .collect()
}
