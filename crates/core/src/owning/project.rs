//! One state of a project: its models by path, read when they are asked for,
//! and what changes from one state to another, in every model.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use qed_ask::Naming;
use qed_model::ir::Model;
use qed_model::library::{Alteration, Change, Element, ElementKind};
use qed_model::tuml::{self, workspace};
use qed_review::risk;
use serde_json::Value;

use super::record;
use crate::{Error, Result, Workspace};

/// A model read, with those it uses.
pub(super) struct Read {
    pub model: Model,
    pub used: Vec<Model>,
}

/// The models of a project, and its policy, in one state.
pub struct Project {
    ws: Workspace,
    /// The name each model declares, by its path.
    names: BTreeMap<String, String>,
    read: RefCell<BTreeMap<String, Rc<Read>>>,
    /// The policy: what problems call it, and its text.
    pub policy: Option<(String, String)>,
}

impl Project {
    /// The project of these texts, each by its path: those that are no model
    /// are passed over, and so are the records of approvals, which are not a
    /// part of what is approved. The policy is not among the texts.
    pub fn new(
        texts: impl IntoIterator<Item = (String, String)>,
        policy: Option<(String, String)>,
    ) -> Project {
        let texts: BTreeMap<String, String> = texts
            .into_iter()
            .filter(|(p, t)| p.ends_with(".tuml") && !record::is_record(t))
            .collect();
        Project {
            names: texts
                .iter()
                .filter_map(|(p, t)| Some((p.clone(), workspace::declared_name(t)?)))
                .collect(),
            ws: Workspace::new(texts),
            read: RefCell::default(),
            policy,
        }
    }

    /// The project with other texts, by path.
    #[must_use]
    pub fn with(&self, changed: &[(String, String)]) -> Project {
        let mut texts: BTreeMap<String, String> = self
            .ws
            .texts()
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect();
        texts.extend(changed.iter().cloned());
        Project::new(texts, self.policy.clone())
    }

    /// The project without the text at a path.
    #[must_use]
    pub fn without(&self, path: &str) -> Project {
        let all = self.ws.texts().filter(|(n, _)| *n != path);
        let all = all.map(|(n, t)| (n.to_string(), t.to_string()));
        Project::new(all, self.policy.clone())
    }

    pub(super) fn paths_of(&self, name: &str) -> Vec<&String> {
        let named = self.names.iter().filter(|(_, n)| *n == name);
        named.map(|(p, _)| p).collect()
    }

    fn text(&self, path: &str) -> String {
        self.ws.text(path).unwrap_or_default()
    }

    /// The model at a path. One that does not read stops the decision: what
    /// cannot be compared cannot be judged.
    pub(super) fn model(&self, path: &str) -> Result<Rc<Read>> {
        if let Some(read) = self.read.borrow().get(path) {
            return Ok(Rc::clone(read));
        }
        let text = self.text(path);
        let used = self.ws.used(path, &text)?;
        let model = tuml::parse_all_with(&text, &used)
            .map_err(|e| Error::unread_all(path, &e))?
            .0;
        let read = Rc::new(Read { model, used });
        let mut all = self.read.borrow_mut();
        Ok(Rc::clone(all.entry(path.to_string()).or_insert(read)))
    }

    /// The models beside `path` that use the model called `name`, directly
    /// or not, and this one: each with its namings and those of what it uses.
    /// With `lenient`, one that does not read is passed over: before the
    /// change, which may repair it.
    fn family(&self, path: &str, name: &str, lenient: bool) -> Result<Family> {
        let directory = |p: &str| {
            p.rsplit_once('/')
                .map_or(String::new(), |d| d.0.to_string())
        };
        let mut family = Family::default();
        for p in self.names.keys() {
            if directory(p) != directory(path) {
                continue;
            }
            // A model beside that does not read, and is not the one that
            // changes, cannot be asked what it reads: it stops the decision
            // only if it says that it uses a model.
            if p != path && workspace::uses_of(&self.text(p)).is_empty() {
                continue;
            }
            let read = match self.model(p) {
                Err(Error::Refused { .. }) if p != path && lenient => continue,
                read => read?,
            };
            if p != path && !read.used.iter().any(|u| u.name == name) {
                continue;
            }
            for m in std::iter::once(&read.model).chain(&read.used) {
                family.add(m);
            }
        }
        Ok(family)
    }
}

/// Models that use one another, by what they name.
#[derive(Default)]
struct Family {
    namings: BTreeMap<String, Vec<Naming>>,
    /// Derived values and operations: what reads one reads what it does.
    computed: BTreeSet<String>,
}

impl Family {
    fn add(&mut self, m: &Model) {
        if self.namings.contains_key(&m.name) {
            return;
        }
        self.namings.insert(m.name.clone(), qed_ask::namings(m));
        let derived = m.classes.iter().flat_map(|c| &c.derived).map(|d| &d.id);
        let all = derived.chain(m.operations.iter().map(|o| &o.id));
        self.computed.extend(all.cloned());
    }

    /// What reads one of `ids`, itself or through derived values and
    /// operations, and what has the parts of one of `classes` by being a kind
    /// of it: the model and the identifier of each.
    fn readers(&self, ids: &[String], classes: &[String]) -> BTreeSet<Reader> {
        let mut out = BTreeSet::new();
        let mut seen: BTreeSet<String> = ids.iter().cloned().collect();
        let mut todo = ids.to_vec();
        while let Some(e) = todo.pop() {
            for (model, n) in self.all().filter(|(_, n)| n.to == e) {
                if let Some(w) = n.within.first().filter(|w| !ids.contains(w)) {
                    out.insert(Reader::new(model, w));
                }
                let through = n.within.iter().filter(|w| self.computed.contains(*w));
                for w in through {
                    if seen.insert(w.clone()) {
                        todo.push(w.clone());
                    }
                }
            }
        }
        let mut seen: BTreeSet<String> = classes.iter().cloned().collect();
        let mut todo = classes.to_vec();
        while let Some(c) = todo.pop() {
            let kinds = self
                .all()
                .filter(|(_, n)| n.to == c && n.feature == "superclass");
            for (model, n) in kinds {
                let Some(w) = n.within.first() else { continue };
                out.insert(Reader::new(model, w));
                if seen.insert(w.clone()) {
                    todo.push(w.clone());
                }
            }
        }
        out
    }

    fn all(&self) -> impl Iterator<Item = (&String, &Naming)> {
        let each = self.namings.iter();
        each.flat_map(|(m, ns)| ns.iter().map(move |n| (m, n)))
    }

    /// What the element `id` of a model names.
    fn named_by(&self, model: &str, id: &str, keep: impl Fn(&Naming) -> bool) -> BTreeSet<String> {
        let own = self.namings.get(model).into_iter().flatten();
        own.filter(|n| n.within.iter().any(|w| w == id) && keep(n))
            .map(|n| n.to.clone())
            .collect()
    }
}

/// An element that reads what changes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Reader {
    pub model: String,
    pub id: String,
}

impl Reader {
    fn new(model: &str, id: &str) -> Reader {
        Reader {
            model: model.to_string(),
            id: id.to_string(),
        }
    }
}

/// A change with what the areas and the needs of a policy ask of it.
pub(super) struct Made {
    /// The name of the model, before and after.
    pub models: BTreeSet<String>,
    pub change: Change,
    pub readers: BTreeSet<Reader>,
    /// What it names, before or after: what a right is on, what an
    /// association links.
    pub names: BTreeSet<String>,
    /// What a transition sets, or the state it leads to.
    pub sets: BTreeSet<String>,
    /// Whether it holds for every element of its model: what the model uses,
    /// or a rule for all its texts.
    pub everywhere: bool,
}

/// A model that changes, in both states; none: it is not there.
pub(super) struct Pair {
    pub name: String,
    pub old: Option<Rc<Read>>,
    pub new: Option<Rc<Read>>,
    pub made: Vec<Made>,
}

/// Every model that changes. Models are told by their paths, and one that
/// goes elsewhere by its name.
pub(super) fn changes(before: &Project, after: &Project) -> Result<Vec<Pair>> {
    let gone = |p: &&String| !after.names.contains_key(*p);
    let mut paths: Vec<(Option<&String>, Option<&String>)> = Vec::new();
    let mut taken: BTreeSet<&String> = BTreeSet::new();
    for (path, name) in &before.names {
        let to = match gone(&path) {
            false => Some(path),
            true => {
                let new = |p: &&String| !before.names.contains_key(*p);
                let there: Vec<_> = after.paths_of(name).into_iter().filter(new).collect();
                let left = before.paths_of(name).into_iter().filter(gone).count();
                match there.as_slice() {
                    [one] if left == 1 => Some(*one),
                    _ => None,
                }
            }
        };
        taken.extend(to);
        paths.push((Some(path), to));
    }
    let new = after.names.keys().filter(|p| !taken.contains(p));
    paths.extend(new.map(|p| (None, Some(p))));
    let mut out = Vec::new();
    for (was, is) in paths {
        if let (Some(a), Some(b)) = (was, is)
            && before.text(a) == after.text(b)
        {
            continue;
        }
        let pair = pair((before, was), (after, is))?;
        if !pair.made.is_empty() {
            out.push(pair);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn pair(
    (before, was): (&Project, Option<&String>),
    (after, is): (&Project, Option<&String>),
) -> Result<Pair> {
    // A model that did not read had no elements: the change that repairs it
    // adds them all, and holds for the whole model.
    let old = match was.map(|p| before.model(p)).transpose() {
        Err(Error::Refused { .. }) if is.is_some() => None,
        old => old?,
    };
    let new = is.map(|p| after.model(p)).transpose()?;
    // Compared with a model of that name with nothing in it, so that each
    // element it had, or has, is a change.
    let nothing = |other: &Option<Rc<Read>>| {
        let m = &other.as_ref().expect("one of the two is there").model;
        tuml::parse(&format!("Model {}, version {}.\n", m.name, m.version)).map_err(Error::unread)
    };
    let model = |r: &Option<Rc<Read>>, other| match r {
        Some(r) => Ok(r.model.clone()),
        None => nothing(other),
    };
    let (a, b) = (model(&old, &new)?, model(&new, &old)?);
    let used: Vec<Model> = [&old, &new]
        .into_iter()
        .flatten()
        .flat_map(|r| r.used.iter().cloned())
        .collect();
    let comparison = qed_review::compare(&a, &b).map_err(Error::unread)?;
    let hazards = risk::every_hazard(&comparison);
    let mut all = qed_review::data(&comparison, &hazards, &used).map_err(Error::unread)?;
    all.extend(untold(&comparison.followed, &b, &all));
    let whole = |alteration, verb: &str, name: &str| {
        let head = Element {
            id: name.to_string(),
            owner: None,
            name: name.to_string(),
            text: format!("Model {name}"),
            description: None,
        };
        Change {
            old: (alteration == Alteration::Removed).then(|| head.clone()),
            new: (alteration == Alteration::Added).then_some(head),
            alteration,
            kind: ElementKind::WholeModel,
            sentence: format!("{verb} the model {name}"),
            wording: false,
            differences: Vec::new(),
            follows: Vec::new(),
            hazards: Vec::new(),
        }
    };
    if old.is_none() {
        all.insert(0, whole(Alteration::Added, "add", &b.name));
    } else if new.is_none() {
        all.insert(0, whole(Alteration::Removed, "remove", &a.name));
    }
    let was = was.filter(|_| old.is_some());
    let families = [(before, was, &a.name, true), (after, is, &b.name, false)]
        .into_iter()
        .filter_map(|(project, path, name, lenient)| Some(project.family(path?, name, lenient)))
        .collect::<Result<Vec<_>>>()?;
    let models: BTreeSet<String> = [&a.name, &b.name].into_iter().cloned().collect();
    // What the model no longer uses may have been what its words meant.
    let unused = a.uses.iter().any(|u| !b.uses.contains(u));
    let made = all.into_iter().map(|change| Made {
        readers: readers(&change, &families),
        names: names(&change, &models, &families, |_| true),
        sets: match change.kind {
            ElementKind::Transition if !change.wording => {
                names(&change, &models, &families, |n| n.feature == "target")
            }
            _ => BTreeSet::new(),
        },
        everywhere: match change.kind {
            ElementKind::WholeModel => {
                old.is_none() || new.is_none() || unused || change.alteration == Alteration::Moved
            }
            ElementKind::TextKind => change.old.as_ref().or(change.new.as_ref()).is_some_and(
                // The most characters of every text of the model.
                |e| e.id == "text maximum",
            ),
            _ => false,
        },
        models: models.clone(),
        change,
    });
    Ok(Pair {
        name: a.name.clone(),
        made: made.collect(),
        old,
        new,
    })
}

/// The identifiers of the element of a change, before and after.
pub(super) fn ids(c: &Change) -> Vec<String> {
    let sides = [&c.old, &c.new].into_iter().flatten();
    let mut out: Vec<String> = sides.map(|e| e.id.clone()).collect();
    out.dedup();
    out
}

/// What reads the element that changes. Another wording, or another name
/// that everything follows, reaches nothing.
fn readers(c: &Change, families: &[Family]) -> BTreeSet<Reader> {
    if c.wording || c.alteration == Alteration::Renamed {
        return BTreeSet::new();
    }
    let mut read = ids(c);
    let owners = [&c.old, &c.new].into_iter().flatten();
    let owners: Vec<String> = owners.filter_map(|e| e.owner.clone()).collect();
    if c.kind == ElementKind::Choice {
        // A value more or less is another set of values.
        read.extend(owners.iter().cloned());
    }
    let all = families.iter();
    all.flat_map(|f| f.readers(&read, &owners))
        .filter(|r| !read.contains(&r.id))
        .collect()
}

/// What the element of a change names, in the places `keep` keeps.
fn names(
    c: &Change,
    models: &BTreeSet<String>,
    families: &[Family],
    keep: impl Fn(&Naming) -> bool + Copy,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for id in ids(c) {
        for f in families {
            out.extend(models.iter().flat_map(|m| f.named_by(m, &id, keep)));
        }
    }
    out
}

/// What differs and no change tells: the order of parts, which matters for
/// transitions, or anything the comparison has no sentence for. A decision
/// passes nothing over in silence.
pub(crate) fn untold(old: &Model, new: &Model, told: &[Change]) -> Vec<Change> {
    let one = |id: &str, what: &str| {
        let side = Element {
            id: id.to_string(),
            owner: None,
            name: id.to_string(),
            text: String::new(),
            description: None,
        };
        Change {
            alteration: Alteration::Changed,
            kind: ElementKind::StateMachine,
            old: Some(side.clone()),
            new: Some(side),
            sentence: format!("change {what} {id}"),
            wording: false,
            differences: Vec::new(),
            follows: Vec::new(),
            hazards: Vec::new(),
        }
    };
    let mut out = Vec::new();
    let machines = |m: &Model| -> BTreeMap<String, Vec<String>> {
        let all = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
        all.map(|s| {
            let ids = s.transitions.iter().map(|t| t.id.clone());
            (s.id.clone(), ids.collect())
        })
        .collect()
    };
    let (was, is) = (machines(old), machines(new));
    for (id, a) in &was {
        let Some(b) = is.get(id) else { continue };
        let common = |x: &Vec<String>, y: &Vec<String>| -> Vec<String> {
            x.iter().filter(|t| y.contains(t)).cloned().collect()
        };
        if common(a, b) != common(b, a) {
            out.push(one(id, "the order of the transitions of"));
        }
    }
    let value = |m: &Model| serde_json::to_value(m).unwrap_or(Value::Null);
    let (a, b) = (value(old), value(new));
    if a == b {
        return out;
    }
    let within = |id: &str, of: &str| {
        let rest = id.strip_prefix(of);
        rest.is_some_and(|r| r.is_empty() || r.starts_with(['.', '[']))
    };
    let known = |id: &str| {
        let each = told.iter().chain(&out);
        each.flat_map(|c| ids(c).into_iter().chain(c.follows.iter().cloned()))
            .any(|t| within(&t, id))
    };
    let mut unknown = Vec::new();
    for (key, list) in a.as_object().into_iter().flatten() {
        for x in list.as_array().into_iter().flatten() {
            let Some(id) = ["id", "name"].iter().find_map(|k| x[k].as_str()) else {
                continue;
            };
            let same = |y: &&Value| ["id", "name"].iter().any(|k| y[k].as_str() == Some(id));
            let there = b[key].as_array().into_iter().flatten().find(same);
            if there.is_some_and(|y| x != y) && !known(id) {
                unknown.push(one(id, "something in"));
            }
        }
    }
    out.extend(unknown);
    if told.is_empty() && out.is_empty() {
        out.push(Change {
            kind: ElementKind::WholeModel,
            alteration: Alteration::Moved,
            ..one(&old.name, "the order of the parts of")
        });
    }
    out
}
