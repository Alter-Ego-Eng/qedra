//! What an edit changes, gathered before anything is written: new values of
//! records, and copies of those that others use too, which must stay as
//! they are for the others.

use std::collections::BTreeMap;

use qed_model::grammar::step_text;
use qed_records::{Copy, Edits, Greatest};
use serde_json::{Map, Value};

use crate::building::{Building, Done, Record, Refused, refuse};
use crate::identity::global_id;

/// Kinds that say how a shape looks, and refer to it: they are no users of it.
const LOOKS: [&str; 3] = [
    "IFCSTYLEDITEM",
    "IFCPRESENTATIONLAYERASSIGNMENT",
    "IFCPRESENTATIONLAYERWITHSTYLE",
];

/// Something that depends on a change, and may no longer hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncertain {
    pub number: String,
    pub why: String,
}

pub struct Draft<'b> {
    pub building: &'b Building,
    /// What the identifiers of new things are made from: the file and the
    /// edit.
    seed: String,
    digest: std::cell::OnceCell<String>,
    set: BTreeMap<String, Map<String, Value>>,
    /// New records by number: the one each is a copy of, and what differs.
    copies: BTreeMap<String, (String, Map<String, Value>)>,
    /// The new records, in the order they were made.
    order: Vec<String>,
    made: Vec<(String, Value)>,
    numbers: Greatest,
    /// What `own` gave for a record and one it refers to.
    owned: BTreeMap<(String, String), String>,
    /// Whether a point is copied before it is changed, though nothing else of the file uses it: a
    /// new record may use it now.
    pub apart: bool,
    pub uncertain: Vec<Uncertain>,
}

/// The attributes of a record as they are written, with the reference `new` for each `old`; none
/// where there is none. Texts and comments stay.
fn instead(content: &str, old: &str, new: &str) -> Option<String> {
    let (mut out, mut rest, mut found) = (String::new(), content, false);
    while let Some(c) = rest.chars().next() {
        let size = match c {
            '\'' => step_text::length(rest).unwrap_or(rest.len()),
            '/' if rest.starts_with("/*") => rest.find("*/").map_or(rest.len(), |n| n + 2),
            '#' => 1 + rest[1..].bytes().take_while(u8::is_ascii_digit).count(),
            _ => c.len_utf8(),
        };
        let part = &rest[..size];
        found |= part == old;
        out.push_str(if part == old { new } else { part });
        rest = &rest[size..];
    }
    found.then_some(out)
}

/// The attributes of a record as they are written, with `new` after `old` where `old` stands in a
/// list; none where it does not (alone, as an attribute of its own). Texts and comments stay.
pub fn in_list(content: &str, old: &str, new: &str) -> Option<String> {
    let (mut parts, mut rest) = (Vec::new(), content);
    while let Some(c) = rest.chars().next() {
        let size = match c {
            '\'' => step_text::length(rest).unwrap_or(rest.len()),
            '/' if rest.starts_with("/*") => rest.find("*/").map_or(rest.len(), |n| n + 2),
            '#' => 1 + rest[1..].bytes().take_while(u8::is_ascii_digit).count(),
            _ => c.len_utf8(),
        };
        parts.push(&rest[..size]);
        rest = &rest[size..];
    }
    let (mut out, mut found, mut depth) = (String::new(), false, 0usize);
    // The attributes of a record may come in the parentheses of the record.
    let outer = usize::from(content.trim_start().starts_with('('));
    for part in &parts {
        out.push_str(part);
        match *part {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            // Only inside a list: an attribute of its own is no list.
            p if p == old && depth > outer => {
                found = true;
                out.push(',');
                out.push_str(new);
            }
            _ => {}
        }
    }
    found.then_some(out)
}

impl<'b> Draft<'b> {
    pub fn new(building: &'b Building, edit: &str) -> Draft<'b> {
        Draft {
            building,
            seed: edit.to_string(),
            digest: std::cell::OnceCell::new(),
            set: BTreeMap::new(),
            copies: BTreeMap::new(),
            order: Vec::new(),
            made: Vec::new(),
            numbers: building.document.greatest(),
            owned: BTreeMap::new(),
            apart: false,
            uncertain: Vec::new(),
        }
    }

    /// A record as the draft leaves it.
    pub fn get(&self, number: &str) -> Done<Record> {
        if let Some((_, value)) = self.made.iter().find(|m| m.0 == number)
            && let Some((class, fields)) = value.as_object().and_then(|o| o.iter().next())
        {
            return Ok(Record {
                number: number.to_string(),
                class: class.clone(),
                fields: fields.as_object().cloned().unwrap_or_default(),
            });
        }
        let (base, changes) = match self.copies.get(number) {
            Some((of, changes)) => (of.as_str(), Some(changes)),
            None => (number, self.set.get(number)),
        };
        let mut record = self.building.get(base)?;
        record.number = number.to_string();
        for (k, v) in changes.into_iter().flatten() {
            record.fields.insert(k.clone(), v.clone());
        }
        Ok(record)
    }

    pub fn set(&mut self, number: &str, field: &str, value: Value) {
        let made = self.made.iter_mut().find(|m| m.0 == number);
        let fields = match (made, self.copies.get_mut(number)) {
            (Some((_, value)), _) => {
                let inner = value.as_object_mut().and_then(|o| o.values_mut().next());
                inner.and_then(Value::as_object_mut)
            }
            (None, Some((_, fields))) => Some(fields),
            (None, None) => Some(self.set.entry(number.to_string()).or_default()),
        };
        if let Some(fields) = fields {
            fields.insert(field.to_string(), value);
        }
    }

    fn number(&mut self) -> Done<String> {
        self.numbers.next().map_err(Refused::from)
    }

    /// A new record of `class`.
    pub fn make(&mut self, class: &str, fields: Value) -> Done<String> {
        let number = self.number()?;
        let mut fields = fields;
        fields["number"] = number.clone().into();
        let mut value = Map::new();
        value.insert(class.to_string(), fields);
        self.made.push((number.clone(), Value::Object(value)));
        self.order.push(number.clone());
        Ok(number)
    }

    /// A copy of a record, whatever refers to it left as it is. Of a thing with
    /// an identity, the copy has one of its own.
    pub fn copy(&mut self, number: &str) -> Done<String> {
        let old = self.get(number)?;
        let new = self.number()?;
        let base = self.copies.get(number).map_or(number, |c| c.0.as_str());
        let base = base.to_string();
        let mut changes = match self.copies.get(number) {
            Some((_, fields)) => fields.clone(),
            None => self.set.get(number).cloned().unwrap_or_default(),
        };
        if let Some(id) = old.text("globalId") {
            changes.insert("globalId".into(), self.identity(&["copy", id]).into());
        }
        self.copies.insert(new.clone(), (base, changes));
        self.order.push(new.clone());
        Ok(new)
    }

    /// A GlobalId for something new, made from the file, the edit, and what
    /// it is for.
    pub fn identity(&self, what: &[&str]) -> String {
        let digest = self.digest.get_or_init(|| self.building.digest());
        let mut parts = vec![digest.as_str(), self.seed.as_str()];
        parts.extend(what);
        global_id(&parts)
    }

    /// The record `child` that `parent` refers to, free to be changed for
    /// `parent` alone: itself when nothing else uses it, else a copy that `parent`
    /// refers to from now on.
    pub fn own(&mut self, parent: &str, child: &str) -> Done<String> {
        let key = (parent.to_string(), child.to_string());
        if let Some(known) = self.owned.get(&key) {
            return Ok(known.clone());
        }
        let own = self.owned_now(parent, child)?;
        self.owned.insert(key, own.clone());
        Ok(own)
    }

    /// What was made for the pair before, by `alone`.
    pub fn known(&self, who: &str, what: &str) -> Option<String> {
        self.owned.get(&(who.into(), what.into())).cloned()
    }

    pub fn know(&mut self, who: &str, what: &str, new: &str) {
        self.owned.insert((who.into(), what.into()), new.into());
    }

    fn owned_now(&mut self, parent: &str, child: &str) -> Done<String> {
        if self.order.iter().any(|n| n == child) {
            return Ok(child.to_string());
        }
        let b = self.building;
        let users: Vec<String> = (b.referrers(child).into_iter())
            .map(|r| b.document.id(r).unwrap_or_default().to_string())
            .collect();
        let looks: Vec<String> = (users.iter())
            .filter(|n| LOOKS.contains(&b.kind(n).as_str()))
            .cloned()
            .collect();
        let others = (users.iter()).any(|n| n != parent && !looks.contains(n));
        if !others
            && !(self.apart && b.kind(child) == "IFCCARTESIANPOINT")
            && !self.order.iter().any(|n| n == parent)
        {
            return Ok(child.to_string());
        }
        let new = self.copy(child)?;
        self.redirect(parent, child, &new)?;
        for look in looks {
            self.uncertain(
                &look,
                format!("it says how {child} looks, which stays as it was for others; the copy of it, {new}, is not styled"),
            );
        }
        Ok(new)
    }

    /// Makes every reference of `from` to `old` one to `new`.
    pub fn redirect(&mut self, from: &str, old: &str, new: &str) -> Done<()> {
        let record = self.get(from)?;
        let mut found = false;
        for (name, value) in &record.fields {
            if name == "number" {
                continue;
            }
            let to: Value = new.into();
            // Of a kind that is not described, only which record it refers to is changed.
            if record.class == "Other" && name == "content" {
                let text = value.as_str().unwrap_or_default();
                if let Some(text) = instead(text, old, new) {
                    found = true;
                    self.set(from, name, text.into());
                }
                continue;
            }
            let fresh = match value {
                Value::String(s) if s == old => to,
                Value::Array(all) if all.iter().any(|x| x == old) => (all.iter())
                    .map(|x| if x == old { to.clone() } else { x.clone() })
                    .collect(),
                _ => continue,
            };
            found = true;
            self.set(from, name, fresh);
        }
        match found {
            true => Ok(()),
            false => refuse(format!("{from} does not refer to {old}")),
        }
    }

    pub fn uncertain(&mut self, number: &str, why: impl Into<String>) {
        let one = Uncertain {
            number: number.to_string(),
            why: why.into(),
        };
        if !self.uncertain.contains(&one) {
            self.uncertain.push(one);
        }
    }

    /// The new records, each with the one it is a copy of.
    pub fn added(&self) -> Vec<(String, Option<String>)> {
        (self.order.iter())
            .map(|n| (n.clone(), self.copies.get(n).map(|c| c.0.clone())))
            .collect()
    }

    /// The draft as edits of the file.
    pub fn edits(&self) -> Edits {
        let copy = (self.order.iter())
            .filter_map(|n| Some((n, self.copies.get(n)?)))
            .map(|(name, (of, set))| Copy {
                of: of.clone(),
                name: name.clone(),
                set: set.clone(),
                referrers: Vec::new(),
            })
            .collect();
        let mut add = BTreeMap::new();
        if !self.made.is_empty() {
            let all = self.made.iter().map(|m| m.1.clone()).collect();
            add.insert("records".to_string(), all);
        }
        Edits {
            set: self.set.clone(),
            copy,
            add,
            remove: Vec::new(),
            text: Map::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::instead;

    #[test]
    fn another_reference_in_a_record_of_an_unknown_kind() {
        let all = "('#12',#12,/* #12 */ (#1,#12),#123)";
        assert_eq!(
            instead(all, "#12", "#900").unwrap(),
            "('#12',#900,/* #12 */ (#1,#900),#123)"
        );
        assert!(instead(all, "#2", "#900").is_none());
    }
}

#[cfg(test)]
mod in_list_tests {
    use super::in_list;

    #[test]
    fn a_reference_in_a_list_gets_a_neighbour() {
        let said = "'0abc',#5,$,$,(#59),#300";
        assert_eq!(
            in_list(said, "#59", "#199").as_deref(),
            Some("'0abc',#5,$,$,(#59,#199),#300")
        );
        let said = "'a#59',#5,'x',$,(#1, #59 ,#2),#59";
        assert_eq!(
            in_list(said, "#59", "#9").as_deref(),
            Some("'a#59',#5,'x',$,(#1, #59,#9 ,#2),#59")
        );
        assert_eq!(in_list("#5,$,#59", "#59", "#9"), None);
        assert_eq!(in_list("#5,#59,#7,(),()", "#59", "#9"), None);
        assert_eq!(in_list("(#5,#59,#7,(),())", "#59", "#9"), None);
        assert_eq!(
            in_list("(#5,(#59),#7)", "#59", "#9").as_deref(),
            Some("(#5,(#59,#9),#7)")
        );
    }
}
