//! A checked model made ready to be evaluated: its classes, attributes and
//! ends found by name, once for every call.

use std::collections::HashMap;

use qed_model::ir::{
    AssociationEnd, Attribute, Class, Derived, Model, Operation, Sensitivity, TextFormat, TypeRef,
    Unit,
};
use qed_model::types::{CharacterKind, Pattern};
use qed_model::units::Declared;

/// A model the gate passed, as written, with what it is asked by name.
#[derive(Debug)]
pub struct Program {
    model: Model,
    classes: HashMap<String, usize>,
    attributes: HashMap<String, (usize, usize)>,
    derived: HashMap<String, (usize, usize)>,
    ends: HashMap<String, (usize, usize)>,
    operations: HashMap<String, usize>,
    /// Each class and those it is a kind of, nearest first.
    lineages: Vec<Vec<usize>>,
    /// What an object of each class is given, by the letters and digits of
    /// the name.
    features: Vec<HashMap<String, Place>>,
}

/// Where a feature is: an attribute of a class, or an end of an association.
#[derive(Debug, Clone, Copy)]
enum Place {
    Attribute(usize, usize),
    End(usize, usize),
}

/// What a fact may give to an object.
#[derive(Debug, Clone, Copy)]
pub enum Feature<'p> {
    Attribute(&'p Attribute),
    /// The far end of an association.
    End(&'p AssociationEnd),
}

/// A name without what languages write differently: `tread length`,
/// `treadLength` and `tread_length` are one.
pub fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Declared for Program {
    fn attribute(&self, id: &str) -> Option<&Attribute> {
        let &(c, a) = self.attributes.get(id)?;
        Some(&self.model.classes[c].attrs[a])
    }

    fn derived(&self, id: &str) -> Option<&Derived> {
        let &(c, d) = self.derived.get(id)?;
        Some(&self.model.classes[c].derived[d])
    }

    fn operation(&self, id: &str) -> Option<&Operation> {
        Some(&self.model.operations[*self.operations.get(id)?])
    }
}

impl Program {
    /// The model with the types and preferences of those it uses
    /// ([`qed_model::tuml::workspace::compose`]).
    pub fn new(model: Model) -> Program {
        let classes: HashMap<String, usize> = model
            .classes
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.clone(), i))
            .collect();
        let mut attributes = HashMap::new();
        let mut derived = HashMap::new();
        for (i, c) in model.classes.iter().enumerate() {
            for (j, a) in c.attrs.iter().enumerate() {
                attributes.insert(a.id.clone(), (i, j));
            }
            for (j, d) in c.derived.iter().enumerate() {
                derived.insert(d.id.clone(), (i, j));
            }
        }
        let ends = model
            .associations
            .iter()
            .enumerate()
            .filter(|(_, a)| a.ends.len() == 2)
            .flat_map(|(i, a)| (0..2).map(move |j| (a.ends[j].id.clone(), (i, j))))
            .collect();
        let operations = model
            .operations
            .iter()
            .enumerate()
            .map(|(i, o)| (o.id.clone(), i))
            .collect();
        let lineages: Vec<Vec<usize>> = (0..model.classes.len())
            .map(|i| {
                let mut line = vec![i];
                while let Some(&next) = model.classes[line[line.len() - 1]]
                    .superclass
                    .as_ref()
                    .and_then(|s| classes.get(s))
                {
                    if line.contains(&next) {
                        break;
                    }
                    line.push(next);
                }
                line
            })
            .collect();
        let features = lineages
            .iter()
            .map(|line| features(&model, line, &classes))
            .collect();
        Program {
            model,
            classes,
            attributes,
            derived,
            ends,
            operations,
            lineages,
            features,
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub(crate) fn class(&self, at: usize) -> &Class {
        &self.model.classes[at]
    }

    /// The class of that identifier.
    pub(crate) fn class_at(&self, id: &str) -> Option<usize> {
        self.classes.get(id).copied()
    }

    /// The class a program calls so.
    pub(crate) fn class_called(&self, name: &str) -> Option<usize> {
        self.class_at(name).or_else(|| {
            let name = plain(name);
            self.model
                .classes
                .iter()
                .position(|c| plain(&c.name) == name || c.synonyms.iter().any(|s| plain(s) == name))
        })
    }

    /// The class and those it is a kind of, nearest first.
    pub(crate) fn lineage(&self, class: usize) -> &[usize] {
        &self.lineages[class]
    }

    pub(crate) fn conforms(&self, class: usize, to: &str) -> bool {
        self.class_at(to)
            .is_some_and(|to| self.lineages[class].contains(&to))
    }

    pub(crate) fn end(&self, id: &str) -> Option<&AssociationEnd> {
        let &(a, e) = self.ends.get(id)?;
        Some(&self.model.associations[a].ends[e])
    }

    /// The other end of the association of an end.
    pub(crate) fn opposite(&self, id: &str) -> Option<&AssociationEnd> {
        let &(a, e) = self.ends.get(id)?;
        Some(&self.model.associations[a].ends[1 - e])
    }

    /// What an object of a class is given by that name.
    pub(crate) fn feature(&self, class: usize, name: &str) -> Option<Feature<'_>> {
        Some(self.at(*self.features[class].get(&plain(name))?))
    }

    fn at(&self, place: Place) -> Feature<'_> {
        match place {
            Place::Attribute(c, a) => Feature::Attribute(&self.model.classes[c].attrs[a]),
            Place::End(a, e) => Feature::End(&self.model.associations[a].ends[e]),
        }
    }

    /// The far ends an object of a class sees, in the order of the model.
    pub(crate) fn ends_of(&self, class: usize) -> Vec<&AssociationEnd> {
        far_ends(&self.model, &self.lineages[class], &self.classes)
            .into_iter()
            .map(|(a, e)| &self.model.associations[a].ends[e])
            .collect()
    }

    /// The value of an enumeration written so: its name, its words, or its
    /// identifier.
    pub(crate) fn literal(&self, enumeration: &str, written: &str) -> Option<&str> {
        let e = self.model.enums.iter().find(|e| e.id == enumeration)?;
        let by = |same: &dyn Fn(&str, &str) -> bool| {
            e.literals
                .iter()
                .find(|l| same(&l.id, &l.name))
                .map(|l| l.id.as_str())
        };
        by(&|id, name| id == written || name == written)
            .or_else(|| by(&|_, name| plain(name) == plain(written)))
    }

    pub(crate) fn format(&self, id: &str) -> Option<&TextFormat> {
        self.model.formats.iter().find(|f| f.id == id)
    }
}

/// The far ends of the associations a class takes part in.
fn far_ends(
    model: &Model,
    line: &[usize],
    classes: &HashMap<String, usize>,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, a) in model.associations.iter().enumerate() {
        if a.ends.len() != 2 {
            continue;
        }
        for (near, end) in a.ends.iter().enumerate() {
            let takes_part = classes
                .get(&end.participant)
                .is_some_and(|c| line.contains(c));
            if takes_part {
                out.push((i, 1 - near));
            }
        }
    }
    out
}

fn features(
    model: &Model,
    line: &[usize],
    classes: &HashMap<String, usize>,
) -> HashMap<String, Place> {
    let mut named = Vec::new();
    for &c in line {
        for (i, a) in model.classes[c].attrs.iter().enumerate() {
            named.push((&a.name, &a.synonyms, Place::Attribute(c, i)));
        }
    }
    for (a, e) in far_ends(model, line, classes) {
        let end = &model.associations[a].ends[e];
        named.push((&end.name, &end.synonyms, Place::End(a, e)));
    }
    let mut out = HashMap::new();
    for (name, _, place) in &named {
        out.entry(plain(name)).or_insert(*place);
    }
    for (_, synonyms, place) in &named {
        for s in *synonyms {
            out.entry(plain(s)).or_insert(*place);
        }
    }
    out
}

/// The class whose objects a type holds.
pub(crate) fn class_of(t: &TypeRef) -> Option<&str> {
    match t {
        TypeRef::ClassTypeRef { target } => Some(target),
        _ => None,
    }
}

/// Whether `a` is shown to fewer people than `b`.
pub(crate) fn stricter(a: Option<&Sensitivity>, b: Option<&Sensitivity>) -> bool {
    let rank = |s: Option<&Sensitivity>| match s {
        None => 0,
        Some(Sensitivity::Personal) => 1,
        Some(Sensitivity::Secret) => 2,
    };
    rank(a) > rank(b)
}

/// How many of `to` one of `from` makes.
pub(crate) fn ratio(from: &Unit, to: &Unit) -> Option<crate::number::Rat> {
    let n = i128::from(from.numerator).checked_mul(to.denominator.into())?;
    let d = i128::from(from.denominator).checked_mul(to.numerator.into())?;
    crate::number::Rat::new(n, d)
}

/// Whether a whole text is written as a pattern says. Every place a part may
/// end at is followed at once, so the work grows with the text and the
/// pattern, never with the ways to match.
pub(crate) fn written_as(p: &Pattern, text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut from = vec![false; chars.len() + 1];
    from[0] = true;
    ends(p, &chars, &from)[chars.len()]
}

fn ends(p: &Pattern, text: &[char], from: &[bool]) -> Vec<bool> {
    let mut out = vec![false; from.len()];
    let starts = || (0..from.len()).filter(|i| from[*i]);
    match p {
        Pattern::PatternText { text: t } => {
            let t: Vec<char> = t.chars().collect();
            for i in starts() {
                if text[i..].starts_with(&t) {
                    out[i + t.len()] = true;
                }
            }
        }
        Pattern::PatternCharacters { kinds, others } => {
            for i in starts().filter(|i| *i < text.len()) {
                let c = text[i];
                let one = |k: &CharacterKind| match k {
                    CharacterKind::Digit => c.is_ascii_digit(),
                    CharacterKind::Letter => c.is_ascii_alphabetic(),
                    CharacterKind::Uppercase => c.is_ascii_uppercase(),
                    CharacterKind::Lowercase => c.is_ascii_lowercase(),
                    CharacterKind::Any => c != '\n',
                };
                if kinds.iter().any(one) || others.as_ref().is_some_and(|o| o.contains(c)) {
                    out[i + 1] = true;
                }
            }
        }
        Pattern::PatternSequence { parts } => {
            out = parts
                .iter()
                .fold(from.to_vec(), |at, part| ends(part, text, &at));
        }
        Pattern::PatternChoice { choices } => {
            for c in choices {
                for (o, e) in out.iter_mut().zip(ends(c, text, from)) {
                    *o |= e;
                }
            }
        }
        Pattern::PatternRepeat {
            pattern,
            minimum,
            maximum,
        } => {
            let mut at = from.to_vec();
            // Beyond as many times as there are characters, a part that
            // still matches is empty: more times change nothing.
            let most = text.len() as i64 + 1;
            for _ in 0..(*minimum).min(most) {
                at = ends(pattern, text, &at);
            }
            out = at.clone();
            let more = maximum.map_or(most, |m| (m - minimum).min(most));
            for _ in 0..more {
                at = ends(pattern, text, &at);
                let before = out.clone();
                for (o, e) in out.iter_mut().zip(&at) {
                    *o |= e;
                }
                if out == before {
                    break;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_every_language_are_one() {
        assert_eq!(plain("tread length"), plain("treadLength"));
        assert_eq!(plain("tread_length"), "treadlength");
    }

    #[test]
    fn texts_are_matched_whole() {
        let m = qed_model::tuml::parse(
            "Model M, version 1.\n\nA RunId is text written as an uppercase letter then \"-\" then 1 to 3 digits then an optional \"x\".\n\nA Run has:\n  - id: run id\n",
        )
        .unwrap();
        let p = m.formats[0].pattern.as_ref().unwrap();
        for (t, holds) in [
            ("A-1", true),
            ("A-123x", true),
            ("A-", false),
            ("A-1234", false),
            ("a-1", false),
            ("A-1x ", false),
            ("", false),
        ] {
            assert_eq!(written_as(p, t), holds, "{t}");
        }
    }
}
