//! The name and the use of a space.

use crate::building::{Done, Record, refuse};
use crate::draft::Draft;

/// The property that says, by the standard's own sets, what a space is
/// occupied for.
const OCCUPANCY: &str = "OccupancyType";

/// Words in the name of a property that may say a use.
const USES: [&str; 7] = [
    "use",
    "usage",
    "occupancy",
    "function",
    "kind",
    "category",
    "purpose",
];

impl Draft<'_> {
    /// Gives a space another short name, another long one, or both.
    pub fn rename(&mut self, space: &Record, name: Option<&str>, long: Option<&str>) -> Done<()> {
        if name.is_none() && long.is_none() {
            return refuse("say the new name, the new long name, or both");
        }
        let b = self.building;
        let mut old = Vec::new();
        for (field, new) in [("name", name), ("longName", long)] {
            let Some(new) = new else { continue };
            if new.chars().any(char::is_control) {
                return refuse("a name is one line of text");
            }
            let was = space.said(field);
            if !was.is_empty() && was != new {
                old.push(was.to_string());
            }
            self.set(&space.number, field, new.into());
        }
        for (set, p) in properties(self, space) {
            let text = p.fields.get("value").and_then(|v| v["text"].as_str());
            if text.is_some_and(|t| old.iter().any(|o| o == t)) {
                self.uncertain(
                    &p.number,
                    format!(
                        "the property {}.{} of the space is its name of before",
                        set.said("name"),
                        p.said("name")
                    ),
                );
            }
        }
        let same = b
            .of_class("Space")
            .map(|r| b.at(r))
            .find(|s| s.number != space.number && name.is_some_and(|n| s.text("name") == Some(n)));
        if let Some(s) = same {
            self.uncertain(
                &s.number,
                format!("the {} has the same name now", s.called()),
            );
        }
        Ok(())
    }

    /// Says what a space is used as.
    pub fn use_as(&mut self, space: &Record, to: &str, property: Option<&str>) -> Done<()> {
        if to.trim().is_empty() || to.chars().any(char::is_control) {
            return refuse("a use is one line of text");
        }
        let b = self.building;
        // Its old uses, wherever they are said.
        let all = properties(self, space);
        let of = |p: &Record| {
            let text = p.fields.get("value").and_then(|v| v["text"].as_str());
            text.unwrap_or_default().to_string()
        };
        let mut old = vec![space.said("objectType").to_string()];
        for (set, p) in &all {
            let name = format!("{}.{}", set.said("name"), p.said("name"));
            if p.said("name") == OCCUPANCY || property == Some(name.as_str()) {
                old.push(of(p));
            }
        }
        old.retain(|o| !o.is_empty() && o != to);
        self.set(&space.number, "objectType", to.into());
        let mut found = property.is_none();
        for (set, p) in all {
            let name = format!("{}.{}", set.said("name"), p.said("name"));
            let asked = property == Some(name.as_str());
            let text = p.fields.get("value").and_then(|v| v["text"].as_str());
            if asked || p.said("name") == OCCUPANCY {
                if text.is_none() && asked {
                    return refuse(format!("the property {name} is no text"));
                }
                found |= asked;
                let Some(_) = text else { continue };
                let set = self.own_definition(space, &set)?;
                let own = self.own(&set, &p.number)?;
                let mut value = p.fields["value"].clone();
                value["text"] = to.into();
                self.set(&own, "value", value);
            } else if let Some(text) = text.filter(|t| !t.is_empty() && *t != to) {
                let label = p.said("name").to_lowercase();
                let how = format!(
                    "some programs read a use there first. To change it too, name it in the edit: \"property\": \"{name}\""
                );
                if old.iter().any(|o| o == text) {
                    self.uncertain(
                        &p.number,
                        format!("the property {name} still says the old use, '{text}': {how}"),
                    );
                } else if USES
                    .iter()
                    .any(|w| label.split([' ', '_']).any(|l| l == *w))
                {
                    self.uncertain(
                        &p.number,
                        format!("the property {name} says '{text}', which may be a use, and was left: {how}"),
                    );
                }
            }
        }
        if !found {
            return refuse(format!(
                "the {} has no property {} of one value",
                space.called(),
                property.unwrap_or_default()
            ));
        }
        for r in b.referrers(&space.number) {
            let n = b.document.id(r).unwrap_or_default();
            if b.kind(n) == "IFCRELASSOCIATESCLASSIFICATION" {
                self.uncertain(
                    n,
                    "the class of the space, by a system outside the file, may say its old use",
                );
            }
        }
        Ok(())
    }

    /// The set of properties, free to be changed for `thing` alone: a copy,
    /// with a relation of its own, when other things have it too.
    pub fn own_definition(&mut self, thing: &Record, set: &Record) -> Done<String> {
        let b = self.building;
        // A type may have it too, or a template name it.
        let others = b.referrers(&set.number).into_iter();
        let shared = others.filter(|r| b.document.class(*r) != "Defines").count() > 0;
        self.alone(thing, "Defines", "definition", &set.number, shared)
    }

    /// What `thing` has through a relation of `class`, free to be changed for it
    /// alone. When others have it too, or `shared` says that something else uses it, `thing` leaves their relation, and
    /// gets one of its own to a copy.
    pub fn alone(
        &mut self,
        thing: &Record,
        class: &str,
        field: &str,
        number: &str,
        shared: bool,
    ) -> Done<String> {
        let key = format!("{class} {}", thing.number);
        if let Some(known) = self.known(&key, number) {
            return Ok(known);
        }
        let b = self.building;
        let all = b.relations(number, class, field);
        let Some(mine) = all
            .iter()
            .find(|r| r.list("objects").contains(&thing.number))
        else {
            return refuse(format!("the {} does not have {number}", thing.called()));
        };
        let objects = mine.list("objects");
        if !shared && all.len() == 1 && objects == [thing.number.clone()] {
            return Ok(number.to_string());
        }
        let copy = self.copy(number)?;
        if objects.len() == 1 {
            self.set(&mine.number, field, copy.clone().into());
        } else {
            let left: Vec<String> = (self.get(&mine.number)?.list("objects").into_iter())
                .filter(|o| *o != thing.number)
                .collect();
            self.set(&mine.number, "objects", left.into());
            let relation = self.copy(&mine.number)?;
            self.set(&relation, "objects", vec![thing.number.clone()].into());
            self.set(&relation, field, copy.clone().into());
        }
        self.know(&key, number, &copy);
        Ok(copy)
    }
}

/// The properties of one value that a thing has itself, each with its set.
fn properties(draft: &Draft<'_>, thing: &Record) -> Vec<(Record, Record)> {
    let b = draft.building;
    let mut out = Vec::new();
    for d in b.relations(&thing.number, "Defines", "objects") {
        let Some(set) = b.find(d.said("definition")) else {
            continue;
        };
        for p in set.list("properties").iter().filter_map(|n| b.find(n)) {
            if p.class == "Property" {
                out.push((set.clone(), p));
            }
        }
    }
    out
}
