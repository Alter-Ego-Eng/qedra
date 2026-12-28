//! Records changed, copied, added and removed in a text that is otherwise
//! left as it is, byte for byte: comments, spaces, records of types the
//! metamodel does not know. Only the values that change are printed again,
//! by the grammar, and what is printed is read back before it is used. No
//! clock and no chance: the same text and the same edits give the same text.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::classes::Kind;
use super::read::{Run, Slot};
use super::{Document, OPAQUE, Reference};
use qed_model::conform::Metamodel;
use qed_model::grammar::unparse;
use qed_model::ir::{AttrKind, Attribute, TypeRef};

/// What to change in a text. The values are instances of the metamodel of
/// the text, whatever it is, so this shape is written here and in the guide
/// rather than in a model.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Edits {
    /// New values of a record, by its identifier, then by attribute.
    pub set: BTreeMap<String, Map<String, Value>>,
    /// Records copied under a new identifier.
    pub copy: Vec<Copy>,
    /// New records, by the name of their list. An identifier that begins
    /// with `?` stands for a free one.
    pub add: BTreeMap<String, Vec<Value>>,
    /// Records removed, by identifier.
    pub remove: Vec<String>,
    /// New values of the text itself, outside its records.
    pub text: Map<String, Value>,
}

/// A copy of a record: one that is shared is copied before it is changed for
/// some of those who refer to it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Copy {
    pub of: String,
    /// Its identifier: a new one, or `?` and a name of your own.
    #[serde(rename = "as")]
    pub name: String,
    /// Values of the copy that differ.
    pub set: Map<String, Value>,
    /// The records that refer to the copy from now on, by identifier.
    #[serde(rename = "for")]
    pub referrers: Vec<String>,
}

/// A record that refers to one that changed, directly or through others.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Reached {
    pub id: String,
    pub class: String,
    /// The reference that leads there: its attribute (`Kit.parts`), none in
    /// a part the metamodel does not describe, and the record it names.
    pub through: Option<String>,
    pub to: String,
}

/// A text edited.
#[derive(Debug, Clone)]
pub struct Edited {
    /// The new text, read again.
    pub document: Document,
    /// The records with new values.
    pub changed: Vec<String>,
    /// The identifiers given, by what the edits call them.
    pub named: BTreeMap<String, String>,
    pub removed: Vec<String>,
    /// The records that may no longer hold: they refer to a changed one by a
    /// reference that carries a change.
    pub affected: Vec<Reached>,
    /// The records nothing can be said of: they lead to a changed one through
    /// a part the metamodel does not describe.
    pub unknown: Vec<Reached>,
    /// The references followed; every one when the grammar names none.
    pub followed: Vec<String>,
    /// The references to a changed or affected record that were not followed,
    /// and how many there are.
    pub passed_over: BTreeMap<String, usize>,
}

type Fails<T> = Result<T, String>;

/// A record's text read alone.
struct Alone {
    value: Value,
    slots: Vec<Slot>,
    /// Its references, by their attribute and text.
    references: Vec<(u16, String)>,
    places: Vec<Reference>,
    class: String,
    id: Option<(usize, usize)>,
}

/// A new record.
struct New {
    list: u16,
    text: String,
    id: Option<String>,
    class: String,
    references: Vec<(u16, String)>,
    /// The references of the record it is a copy of: one that found no record
    /// there may find none here.
    known: Vec<(u16, String)>,
}

/// What an edit makes of the records.
#[derive(Default)]
struct Work {
    /// The new text of a record.
    fresh: BTreeMap<usize, String>,
    /// Those with new values or references.
    changed: BTreeSet<usize>,
    removed: BTreeSet<usize>,
    added: Vec<New>,
    named: BTreeMap<String, String>,
}

/// The greatest number among the identifiers seen, and what stands before it.
#[derive(Debug, Clone, Default)]
pub struct Greatest {
    prefix: Option<String>,
    number: u64,
}

impl Greatest {
    fn look(&mut self, id: &str) {
        let digits = id.len() - id.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (before, number) = id.split_at(id.len() - digits);
        if let Ok(n) = number.parse::<u64>()
            && (self.prefix.is_none() || n > self.number)
        {
            (self.prefix, self.number) = (Some(before.to_string()), n);
        }
    }

    /// The next free identifier; it is not given again.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<String, String> {
        let prefix = (self.prefix.as_ref()).ok_or("no record has a number to go on from")?;
        self.number =
            (self.number.checked_add(1)).ok_or("the numbers of the records are used up")?;
        Ok(format!("{prefix}{}", self.number))
    }
}

impl Document {
    /// The greatest number of a record, or of a reference to one: a number
    /// that nothing takes may still be referred to.
    pub fn greatest(&self) -> Greatest {
        let mut last = Greatest::default();
        (0..self.len())
            .filter_map(|r| self.id(r))
            .for_each(|id| last.look(id));
        (0..self.references.len()).for_each(|r| last.look(self.reference_text(r)));
        last
    }

    /// This text with `edits`; or every reason why not.
    pub fn edit(&self, edits: &Edits) -> Result<Edited, Vec<String>> {
        let mut work = Work::default();
        let mut problems = Vec::new();
        let named = self.names(edits).map_err(|e| vec![e])?;
        work.named = named;
        let mut tell = |r: Fails<()>| {
            if let Err(e) = r {
                problems.push(e);
            }
        };
        for c in &edits.copy {
            tell(self.copy(c, &mut work));
        }
        for (id, fields) in &edits.set {
            tell(self.set(id, fields, &mut work));
        }
        for (list, items) in &edits.add {
            for v in items {
                tell(self.add(list, v, &mut work));
            }
        }
        for id in &edits.remove {
            tell(self.remove(id, &mut work));
        }
        let own = match self.own(&edits.text, &work) {
            Ok(own) => own,
            Err(e) => {
                tell(Err(e));
                Vec::new()
            }
        };
        if problems.is_empty() {
            problems = self.broken(&work);
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let text = self.spliced(&work, own).map_err(|e| vec![e])?;
        let document = self.reader.read(text).map_err(|p| {
            vec![format!(
                "the text edited no longer reads, line {}: {}",
                p[0].line, p[0].message
            )]
        })?;
        if document.len() + work.removed.len() != self.len() + work.added.len() {
            return Err(vec![
                "the text edited does not read as the records it was given".into(),
            ]);
        }
        // A value of the text itself refers to records too.
        let known: BTreeSet<&str> = self
            .own_references
            .iter()
            .map(|r| self.text_of(r))
            .collect();
        let lost: Vec<String> = (document.own_references.iter())
            .map(|r| document.text_of(r))
            .filter(|to| !known.contains(to) && document.find(to).is_none())
            .map(|to| format!("the text refers to {to}, which is no record"))
            .collect();
        if !lost.is_empty() {
            return Err(lost);
        }
        let ids = |records: &BTreeSet<usize>| -> Vec<String> {
            records
                .iter()
                .filter_map(|r| self.id(*r).map(String::from))
                .collect()
        };
        let mut out = Edited {
            changed: ids(&work.changed),
            removed: ids(&work.removed),
            named: work.named,
            affected: Vec::new(),
            unknown: Vec::new(),
            followed: (self.reader.carriers.iter())
                .filter_map(|f| self.through(*f).map(String::from))
                .collect(),
            passed_over: BTreeMap::new(),
            document,
        };
        out.reach();
        Ok(out)
    }

    fn metamodel(&self) -> Metamodel<'_> {
        Metamodel::new(&self.reader.metamodel)
    }

    /// The identifiers of the new records: those asked for, and for `?NAME`
    /// the numbers after the greatest in the text, in the order of the edits.
    fn names(&self, edits: &Edits) -> Fails<BTreeMap<String, String>> {
        let model = self.metamodel();
        let mut asked: Vec<String> = edits.copy.iter().map(|c| c.name.clone()).collect();
        for v in edits.add.values().flatten() {
            let (class, fields) = tagged(v);
            let fields = fields.and_then(Value::as_object);
            // In a list of one class, no kind is written.
            let class = class.or_else(|| {
                let list = edits
                    .add
                    .iter()
                    .find(|(_, all)| all.iter().any(|x| std::ptr::eq(x, v)))?;
                self.element_class(list.0)
            });
            let (Some(fields), Some(class)) = (fields, class.and_then(|c| model.class(&c))) else {
                continue;
            };
            let id = model.attributes(class).into_iter().find(|a| is_id(a));
            if let Some(Value::String(id)) = id.and_then(|a| fields.get(&a.name)) {
                asked.push(id.clone());
            }
        }
        let mut out = BTreeMap::new();
        let mut last = Greatest::default();
        if asked.iter().any(|a| a.starts_with('?')) {
            last = self.greatest();
            asked
                .iter()
                .filter(|a| !a.starts_with('?'))
                .for_each(|a| last.look(a));
        }
        for a in asked {
            let id = if a.starts_with('?') {
                last.next()
                    .map_err(|e| format!("{e}: give {a} an identifier of its own"))?
            } else {
                a.clone()
            };
            if self.find(&id).is_some() || self.is_doubled(&id) || out.values().any(|x| *x == id) {
                return Err(format!("{id} is the identifier of another record"));
            }
            if let Some(c) = self.reader.identifiers
                && let Kind::Pattern(w) = &self.reader.words[usize::from(c)].kind
                && !w.holds(&id)
            {
                return Err(format!("{id:?} is no identifier of this format"));
            }
            if out.insert(a.clone(), id).is_some() {
                return Err(format!("two new records are called {a}"));
            }
        }
        Ok(out)
    }

    /// The class of the elements of a list of records.
    fn element_class(&self, list: &str) -> Option<String> {
        let model = self.metamodel();
        match &model.attribute(&model.root()?.name, list)?.r#type {
            TypeRef::ClassTypeRef { target } => Some(target.clone()),
            _ => None,
        }
    }

    fn known(&self, id: &str) -> Fails<usize> {
        self.find(id).ok_or_else(|| match self.is_doubled(id) {
            true => format!("two records are called {id}: which one is meant is not guessed"),
            false => format!("no record is called {id}"),
        })
    }

    /// The record `id`, when it can be edited: one that does not fit the
    /// rule of its kind is kept as it is written.
    fn editable(&self, id: &str) -> Fails<usize> {
        let record = self.known(id)?;
        match self.misfit(record) {
            None => Ok(record),
            Some(p) => Err(format!(
                "{id} is kept as it is written and not edited, since it is not as its kind is written: line {}, column {}: {}",
                p.line, p.column, p.message
            )),
        }
    }

    /// Why a reference to `id` leads nowhere.
    fn nowhere(&self, id: &str) -> &'static str {
        match self.is_doubled(id) {
            true => "by which two records are called",
            false => "which is no record",
        }
    }

    fn list_of(&self, name: &str) -> Fails<u16> {
        self.lists
            .iter()
            .map(|l| l.0)
            .find(|l| self.reader.attribute_name(*l) == name)
            .ok_or_else(|| format!("the text has no list of records called {name}"))
    }

    /// The text of a record as the edits leave it so far.
    fn now<'a>(&'a self, record: usize, work: &'a Work) -> &'a str {
        work.fresh
            .get(&record)
            .map_or(&self.text[self.span(record)], String::as_str)
    }

    /// The text of one record, read alone and whole.
    fn alone(&self, list: u16, text: &str) -> Fails<Alone> {
        let mut last = String::new();
        for (_, node, _) in self.reader.elements.iter().filter(|e| e.0 == list) {
            let mut run = Run::new(&self.reader, text);
            let read = run.element(*node, list).and_then(|v| {
                run.finish()?;
                Ok(v)
            });
            match read {
                Ok(value) => {
                    let of = |r: &Reference| {
                        let at = r.at as usize;
                        text[at..at + usize::from(r.size)].to_string()
                    };
                    return Ok(Alone {
                        class: tagged(&value)
                            .0
                            .or_else(|| self.element_class(self.reader.attribute_name(list)))
                            .unwrap_or_default(),
                        references: run
                            .references
                            .iter()
                            .map(|r| (r.attribute, of(r)))
                            .collect(),
                        slots: run.slots,
                        places: run.references,
                        id: run.id,
                        value,
                    });
                }
                Err(e) => last = e.message,
            }
        }
        Err(last)
    }

    fn copy(&self, c: &Copy, work: &mut Work) -> Fails<()> {
        let of = self.editable(&c.of)?;
        let list = self.entries[of].list;
        self.alone_in(list)?;
        let id = work.named[&c.name].clone();
        let text = &self.text[self.span(of)];
        let (at, size) = self
            .alone(list, text)?
            .id
            .ok_or("the record has no identifier")?;
        let mut copy = format!("{}{id}{}", &text[..at], &text[at + size..]);
        if !c.set.is_empty() {
            copy = self
                .with(list, &copy, &c.set, work)
                .map_err(|e| format!("the copy of {}: {e}", c.of))?;
        }
        let read = self.alone(list, &copy)?;
        work.added.push(New {
            list,
            text: copy,
            id: Some(id.clone()),
            class: read.class,
            references: read.references,
            known: self.referred(of),
        });
        for r in &c.referrers {
            let record = self.editable(r)?;
            let list = self.entries[record].list;
            let text = self.now(record, work).to_string();
            let read = self.alone(list, &text)?;
            let mut out = String::new();
            let mut at = 0;
            for (place, (_, to)) in read.places.iter().zip(&read.references) {
                if *to == c.of {
                    out += &text[at..place.at as usize];
                    out += &id;
                    at = place.at as usize + to.len();
                }
            }
            if at == 0 {
                return Err(format!("{r} does not refer to {}", c.of));
            }
            out += &text[at..];
            work.fresh.insert(record, out);
            work.changed.insert(record);
        }
        Ok(())
    }

    fn set(&self, id: &str, fields: &Map<String, Value>, work: &mut Work) -> Fails<()> {
        let record = self.editable(id)?;
        let list = self.entries[record].list;
        let old = self.now(record, work).to_string();
        let new = self
            .with(list, &old, fields, work)
            .map_err(|e| format!("{id}: {e}"))?;
        if new != old {
            work.fresh.insert(record, new);
            work.changed.insert(record);
        }
        Ok(())
    }

    /// The text of a record with new values: in place of the old ones when
    /// that reads as it should, else the record written anew.
    fn with(
        &self,
        list: u16,
        text: &str,
        fields: &Map<String, Value>,
        work: &Work,
    ) -> Fails<String> {
        let old = self.alone(list, text)?;
        let model = self.metamodel();
        let mut value = old.value.clone();
        let inner = inner_mut(&mut value).ok_or("a record without attributes has none to set")?;
        let mut changed = Vec::new();
        for (name, v) in fields {
            let a = model
                .attribute(&old.class, name)
                .ok_or_else(|| format!("a {} has no attribute `{name}`", old.class))?;
            if is_id(a) {
                return Err("an identifier is not changed: copy the record, or add another".into());
            }
            let mut v = model.attribute_value(a, v)?;
            rename_in(&model, a, &mut v, &work.named);
            if inner.get(name) != Some(&v) {
                changed.push(name.clone());
                inner.insert(name.clone(), v);
            }
        }
        if changed.is_empty() {
            return Ok(text.to_string());
        }
        let (fresh, read) = self.written(list, &value)?;
        for choice in [false, true] {
            if let Some(new) = replaced(text, &old.slots, &fresh, &read.slots, &changed, choice)
                && self.alone(list, &new).is_ok_and(|x| x.value == value)
            {
                return Ok(new);
            }
        }
        Ok(fresh)
    }

    /// A record printed, once it is read back as what it should be.
    fn written(&self, list: u16, value: &Value) -> Fails<(String, Alone)> {
        let mut last = "the grammar writes no such record".to_string();
        for (_, _, term) in self.reader.elements.iter().filter(|e| e.0 == list) {
            match unparse::print_term(&self.reader.grammar, term, value) {
                Ok(text) => {
                    let text = text.trim().to_string();
                    match self.alone(list, &text) {
                        Ok(read) if read.value == *value => return Ok((text, read)),
                        Ok(_) => last = format!("what is written, {text}, reads as something else"),
                        Err(e) => last = format!("what is written, {text}, does not read: {e}"),
                    }
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Whether the elements of a list stand alone in the text.
    fn alone_in(&self, list: u16) -> Fails<()> {
        match self.reader.plain.contains(&list) {
            true => Ok(()),
            false => Err(format!(
                "the grammar writes words between the records of {}: one can be changed there, not added or removed",
                self.reader.attribute_name(list)
            )),
        }
    }

    fn add(&self, list: &str, v: &Value, work: &mut Work) -> Fails<()> {
        let at = self.list_of(list)?;
        self.alone_in(at)?;
        let class = self.element_class(list).unwrap_or_default();
        let model = self.metamodel();
        let mut v = model.object_at(&class, v, list)?;
        rename(&model, &class, &mut v, &work.named);
        let (text, read) = self.written(at, &v).map_err(|e| format!("{list}: {e}"))?;
        let id = read.id.map(|(at, size)| text[at..at + size].to_string());
        work.added.push(New {
            list: at,
            text,
            id,
            class: read.class,
            references: read.references,
            known: Vec::new(),
        });
        Ok(())
    }

    fn remove(&self, id: &str, work: &mut Work) -> Fails<()> {
        let record = self.known(id)?;
        self.alone_in(self.entries[record].list)?;
        if work.fresh.contains_key(&record) {
            return Err(format!("{id} is both changed and removed"));
        }
        match work.removed.insert(record) {
            true => Ok(()),
            false => Err(format!("{id} is removed twice")),
        }
    }

    /// The changes of the text outside its records.
    fn own(&self, fields: &Map<String, Value>, work: &Work) -> Fails<Vec<(usize, usize, String)>> {
        if fields.is_empty() {
            return Ok(Vec::new());
        }
        let model = self.metamodel();
        let root = model.root().ok_or("the metamodel has no class")?;
        let mut value = self.root.clone();
        let mut changed = Vec::new();
        for (name, v) in fields {
            let a = model
                .attribute(&root.name, name)
                .filter(|_| self.list_of(name).is_err())
                .ok_or_else(|| format!("the text has no value `{name}`"))?;
            let mut v = model.attribute_value(a, v)?;
            rename_in(&model, a, &mut v, &work.named);
            if value.get(name) != Some(&v) {
                value.insert(name.clone(), v);
                changed.push(name.clone());
            }
        }
        if changed.is_empty() {
            return Ok(Vec::new());
        }
        // The text written with no record: only its own values.
        let mut bare = value.clone();
        for (l, _) in &self.lists {
            bare.insert(
                self.reader.attribute_name(*l).to_string(),
                Value::Array(Vec::new()),
            );
        }
        let g = &self.reader.grammar;
        let fresh = unparse::print(g, &g.start, &Value::Object(bare))?;
        let read = self
            .reader
            .read(fresh.as_str())
            .map_err(|p| format!("what is written does not read: {}", p[0].message))?;
        for choice in [false, true] {
            if let Some(places) = replacements(&self.slots, &fresh, &read.slots, &changed, choice) {
                let new = splice(&self.text, &places);
                if self.reader.read(new).is_ok_and(|d| d.root == value) {
                    return Ok(places);
                }
            }
        }
        Err(format!(
            "{} cannot be changed alone in this text",
            changed.join(", ")
        ))
    }

    /// The references of a record as it is in the text.
    fn referred(&self, record: usize) -> Vec<(u16, String)> {
        self.of_record(record)
            .map(|i| {
                let to = self.reference_text(i).to_string();
                (self.references[i].attribute, to)
            })
            .collect()
    }

    /// The references that the edits would leave without a record, or lead to
    /// one of another class.
    fn broken(&self, work: &Work) -> Vec<String> {
        let mut out = Vec::new();
        let new: BTreeMap<&str, &str> = work
            .added
            .iter()
            .filter_map(|n| Some((n.id.as_deref()?, n.class.as_str())))
            .collect();
        let fresh: BTreeMap<usize, Vec<(u16, String)>> = work
            .fresh
            .iter()
            .filter_map(|(r, text)| {
                let read = self.alone(self.entries[*r].list, text).ok()?;
                Some((*r, read.references))
            })
            .collect();
        let mut look = |who: &str, now: &[(u16, String)], before: &[(u16, String)]| {
            for (attribute, to) in now {
                if before.iter().any(|b| b.0 == *attribute && b.1 == *to) {
                    continue;
                }
                let class = match self.find(to) {
                    // Told with the record that is removed.
                    Some(r) if work.removed.contains(&r) => continue,
                    Some(r) => Some(self.class(r)),
                    None => new.get(to.as_str()).copied(),
                };
                let Some(class) = class else {
                    out.push(format!("{who} refers to {to}, {}", self.nowhere(to)));
                    continue;
                };
                let may = |k| self.may_refer(*attribute, k);
                if !self.reader.class(class).is_some_and(may) {
                    out.push(format!(
                        "{who} refers to {to}, a {class}, by {}",
                        self.through(*attribute).unwrap_or_default()
                    ));
                }
            }
        };
        for (r, now) in &fresh {
            look(self.id(*r).unwrap_or("a record"), now, &self.referred(*r));
        }
        for n in &work.added {
            let who = n.id.as_deref().unwrap_or("a new record");
            look(who, &n.references, &n.known);
        }
        for r in &work.removed {
            let id = self.id(*r).unwrap_or_default();
            let names = |refers: &[(u16, String)]| refers.iter().any(|(_, to)| to == id);
            let mut holders: Vec<usize> = self.referring(*r).into_iter().map(|x| x.0).collect();
            holders.dedup();
            let mut who: Vec<&str> = holders
                .into_iter()
                .filter(|h| !work.removed.contains(h))
                .filter(|h| fresh.get(h).is_none_or(|now| names(now)))
                .map(|h| self.id(h).unwrap_or("a record without a name"))
                .collect();
            let new = work.added.iter().filter(|n| names(&n.references));
            who.extend(new.map(|n| n.id.as_deref().unwrap_or("a new record")));
            if (self.own_references.iter()).any(|o| self.text_of(o) == id) {
                who.push("the text itself");
            }
            if !who.is_empty() {
                let more = match who.len().saturating_sub(10) {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                who.truncate(10);
                out.push(format!(
                    "{id} cannot be removed: it is still referred to by {}{more}",
                    who.join(", ")
                ));
            }
        }
        out
    }

    /// The text with every change in its place.
    fn spliced(&self, work: &Work, mut places: Vec<(usize, usize, String)>) -> Fails<String> {
        for (r, text) in &work.fresh {
            let span = self.span(*r);
            places.push((span.start, span.end, text.clone()));
        }
        for r in &work.removed {
            let span = self.lines_of(self.span(*r));
            places.push((span.start, span.end, String::new()));
        }
        let end = match self.text.find('\n') {
            Some(n) if self.text[..n].ends_with('\r') => "\r\n",
            _ => "\n",
        };
        for (list, empty) in &self.lists {
            let new = work.added.iter().filter(|n| n.list == *list);
            let new: Vec<String> = new.map(|n| n.text.replace('\n', end)).collect();
            if new.is_empty() {
                continue;
            }
            let of_list = |r: &usize| self.entries[*r].list == *list;
            let mut records = 0..self.len();
            let last = (0..self.len())
                .rev()
                .find(|r| of_list(r) && !work.removed.contains(r));
            if last.is_none()
                && let Some(first) = records.find(of_list)
            {
                // Every record there goes: the new ones take their place.
                let at = self.lines_of(self.span(first)).start;
                let text: String = new.iter().map(|t| format!("{t}{end}")).collect();
                places.push((at, at, text));
                continue;
            }
            let at = last.map_or(*empty as usize, |r| self.span(r).end);
            // A comment after the last record on its line stays there.
            let rest = &self.text[at..];
            let line = rest.find('\n').unwrap_or(rest.len());
            let beside = rest[..line].trim_end_matches('\r');
            let comment = self.reader.comments.iter().any(|c| {
                beside.trim_start().starts_with(&c.start)
                    && c.end.as_ref().is_none_or(|e| beside.ends_with(e.as_str()))
            });
            let at = at + if comment { beside.len() } else { 0 };
            let text: String = new.iter().map(|t| format!("{end}{t}")).collect();
            places.push((at, at, text));
        }
        places.sort_by_key(|p| (p.0, p.1));
        for w in places.windows(2) {
            if w[1].0 < w[0].1 {
                return Err("two changes meet at one place of the text".into());
            }
        }
        Ok(splice(&self.text, &places))
    }

    /// The span of a record removed: its whole lines when nothing else is on
    /// them.
    fn lines_of(&self, span: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let start = self.text[..span.start].rfind('\n').map_or(0, |n| n + 1);
        let rest = &self.text[span.end..];
        let line = rest.find('\n').map_or(rest.len(), |n| n + 1);
        let blank = |t: &str| t.trim().is_empty();
        match blank(&self.text[start..span.start]) && blank(&rest[..line]) {
            true => start..span.end + line,
            false => span,
        }
    }
}

/// `text` with each place replaced, in their order.
fn splice(text: &str, places: &[(usize, usize, String)]) -> String {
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

/// The places of `changed` in the slots of a text, replaced by what stands
/// at theirs in a text written anew: each value alone where it has a place in
/// both, or else, and always with `choice`, the smallest choice of the grammar
/// it is in.
fn replacements(
    old: &[Slot],
    fresh: &str,
    new: &[Slot],
    changed: &[String],
    choice: bool,
) -> Option<Vec<(usize, usize, String)>> {
    let place = |slots: &[Slot], name: &String, choice: bool| -> Option<(usize, usize)> {
        let mut of = slots
            .iter()
            .filter(|s| s.choice == choice && s.fields.contains(name) && s.to > s.from);
        if choice {
            return of.min_by_key(|s| s.to - s.from).map(|s| (s.from, s.to));
        }
        let first = of.next()?;
        Some(of.fold((first.from, first.to), |(from, to), s| {
            (from.min(s.from), to.max(s.to))
        }))
    };
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    for name in changed {
        let value = match choice {
            true => None,
            false => place(old, name, false).zip(place(new, name, false)),
        };
        // One of several in one choice (a value, or the sign that it is
        // computed) may have no place of its own: the text is read back.
        let Some(((from, to), (a, b))) =
            value.or_else(|| place(old, name, true).zip(place(new, name, true)))
        else {
            continue;
        };
        let one = (from, to, fresh[a..b].to_string());
        if !out.contains(&one) {
            out.push(one);
        }
    }
    if out.is_empty() {
        return None;
    }
    out.sort();
    out.windows(2).all(|w| w[0].1 <= w[1].0).then_some(out)
}

fn replaced(
    text: &str,
    old: &[Slot],
    fresh: &str,
    new: &[Slot],
    changed: &[String],
    choice: bool,
) -> Option<String> {
    Some(splice(
        text,
        &replacements(old, fresh, new, changed, choice)?,
    ))
}

fn is_id(a: &Attribute) -> bool {
    matches!(
        a.r#type,
        TypeRef::PrimTypeRef {
            prim: qed_model::ir::PrimType::Id
        }
    )
}

/// The kind a value stands under, and its fields; no kind for an object of
/// a class that is not abstract.
fn tagged(v: &Value) -> (Option<String>, Option<&Value>) {
    match v {
        Value::Object(o) if o.len() == 1 => {
            let (k, x) = o.iter().next().expect("one entry");
            match k.starts_with(|c: char| c.is_ascii_uppercase()) && x.is_object() {
                true => (Some(k.clone()), Some(x)),
                false => (None, Some(v)),
            }
        }
        Value::String(s) => (Some(s.clone()), None),
        _ => (None, Some(v)),
    }
}

fn inner_mut(v: &mut Value) -> Option<&mut Map<String, Value>> {
    let kind = tagged(v).0;
    match kind {
        Some(k) => v.get_mut(&k)?.as_object_mut(),
        None => v.as_object_mut(),
    }
}

/// The names the edits give new records replaced by their identifiers,
/// wherever an identifier stands.
fn rename(m: &Metamodel<'_>, class: &str, v: &mut Value, named: &BTreeMap<String, String>) {
    let kind = tagged(v).0.filter(|k| m.is_a(k, class));
    let class = kind.as_deref().unwrap_or(class).to_string();
    let Some(c) = m.class(&class) else { return };
    let fields = match kind {
        Some(k) => v.get_mut(&k),
        None => Some(v),
    };
    let Some(Value::Object(fields)) = fields else {
        return;
    };
    for a in m.attributes(c) {
        if let Some(x) = fields.get_mut(&a.name) {
            rename_in(m, a, x, named);
        }
    }
}

fn rename_in(m: &Metamodel<'_>, a: &Attribute, v: &mut Value, named: &BTreeMap<String, String>) {
    if let Value::Array(items) = v {
        items.iter_mut().for_each(|x| rename_in(m, a, x, named));
        return;
    }
    match &a.r#type {
        TypeRef::ClassTypeRef { target } if a.kind != AttrKind::Ref => rename(m, target, v, named),
        _ if is_id(a) || a.kind == AttrKind::Ref => {
            if let Some(id) = v.as_str().and_then(|s| named.get(s)) {
                *v = id.clone().into();
            }
        }
        _ => {}
    }
}

impl Edited {
    /// Finds what the changes reach.
    fn reach(&mut self) {
        let d = &self.document;
        let starts: Vec<usize> = self.changed.iter().filter_map(|id| d.find(id)).collect();
        let carries = |a: u16| {
            a != OPAQUE && (d.reader.carriers.is_empty() || d.reader.carriers.contains(&a))
        };
        let entry = |x: &(usize, u16), to: usize| Reached {
            id: d.id(x.0).unwrap_or_default().to_string(),
            class: d.class(x.0).to_string(),
            through: d.through(x.1).map(String::from),
            to: d.id(to).unwrap_or_default().to_string(),
        };
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let mut opaque: Vec<((usize, u16), usize)> = Vec::new();
        let mut todo = std::collections::VecDeque::from(starts.clone());
        let mut done: BTreeSet<usize> = starts.iter().copied().collect();
        while let Some(to) = todo.pop_front() {
            for x in d.referring(to) {
                if carries(x.1) {
                    if x.0 != to && seen.insert(x.0) {
                        self.affected.push(entry(&x, to));
                    }
                    if done.insert(x.0) {
                        todo.push_back(x.0);
                    }
                } else if x.1 == OPAQUE {
                    opaque.push((x, to));
                } else {
                    let name = d.through(x.1).unwrap_or_default().to_string();
                    *self.passed_over.entry(name).or_default() += 1;
                }
            }
        }
        // What is reached through a part nobody described: nothing is known
        // of it, nor of what refers to it.
        let mut todo = std::collections::VecDeque::from(opaque);
        while let Some((x, to)) = todo.pop_front() {
            if done.insert(x.0) || starts.contains(&x.0) && seen.insert(x.0) {
                self.unknown.push(entry(&x, to));
                for y in d.referring(x.0) {
                    if y.1 == OPAQUE || carries(y.1) {
                        todo.push_back((y, x.0));
                    }
                }
            }
        }
    }
}
