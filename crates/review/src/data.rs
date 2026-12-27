//! A change set as data: the changes of `model/self/library.tuml`, which a
//! program turns into words of its own.

use qed_model::ir::Model;
use qed_model::library::{Alteration, Change, Element as Said, ElementKind as Of, Hazard, Stake};
use qed_model::merging;
use qed_model::tuml::{Element, ElementKind, PrintError, names::last_segment};

use crate::changes::{Comparison, Kind, name};
use crate::differences::differences;
use crate::risk::{self, Category};

/// Every change, in the order to read them: the most serious first, those
/// that mention one another together. `used` are the models both states use.
pub fn data(
    c: &Comparison<'_>,
    hazards: &[risk::Hazard],
    used: &[Model],
) -> Result<Vec<Change>, PrintError> {
    let mut said: Vec<_> = differences(c, used)?.into_iter().map(Some).collect();
    let order = risk::review_order(&c.items, hazards);
    let one = |k: usize| {
        let i = &c.items[k];
        let differences = said[k].take().unwrap_or_default();
        Change {
            alteration: alteration(i.kind),
            kind: kind(i.element().kind),
            old: i.before.as_ref().map(written),
            new: i.after.as_ref().map(written),
            sentence: i.sentence.clone(),
            wording: i.kind == Kind::Changed
                && !differences.is_empty()
                && differences.iter().all(|d| merging::said(&d.property)),
            differences,
            follows: i.follows.iter().map(|e| e.id.clone()).collect(),
            hazards: hazards
                .iter()
                .filter(|h| h.item == k)
                .map(|h| Hazard {
                    stake: stake(h.category),
                    consequence: h.fact.consequence.clone(),
                    property: h.fact.property.map(str::to_string),
                    old: h.fact.before.clone(),
                    new: h.fact.after.clone(),
                    sentence: h.sentence.clone(),
                })
                .collect(),
        }
    };
    Ok(order.into_iter().map(one).collect())
}

/// An element as a person is told it.
pub fn written(e: &Element) -> Said {
    // A declaration is a part of nothing.
    let part = !e.owner.is_empty() && e.owner != last_segment(&e.id) && e.owner != e.id;
    let name = name(e);
    Said {
        id: e.id.clone(),
        owner: part.then(|| e.owner.clone()),
        name: match e.kind {
            ElementKind::Model => e.id.clone(),
            _ => name.trim_matches('"').to_string(),
        },
        text: e.text.clone(),
        description: e.description.clone(),
    }
}

fn alteration(k: Kind) -> Alteration {
    match k {
        Kind::Added => Alteration::Added,
        Kind::Changed => Alteration::Changed,
        Kind::Renamed => Alteration::Renamed,
        Kind::Moved => Alteration::Moved,
        Kind::Removed => Alteration::Removed,
    }
}

fn stake(c: Category) -> Stake {
    match c {
        Category::Safety => Stake::Safety,
        Category::Data => Stake::Data,
        Category::Interface => Stake::Interface,
        Category::Behaviour => Stake::Behaviour,
        Category::Resources => Stake::Resources,
    }
}

fn kind(k: ElementKind) -> Of {
    match k {
        ElementKind::Model => Of::WholeModel,
        ElementKind::Enum => Of::Enumeration,
        ElementKind::TextFormat => Of::TextKind,
        ElementKind::Literal => Of::Choice,
        ElementKind::Class => Of::Class,
        ElementKind::Attribute => Of::Attribute,
        ElementKind::Derived => Of::DerivedValue,
        ElementKind::Rule => Of::Rule,
        ElementKind::StateMachine => Of::StateMachine,
        ElementKind::State => Of::State,
        ElementKind::Transition => Of::Transition,
        ElementKind::Association => Of::Association,
        ElementKind::End => Of::AssociationEnd,
        ElementKind::Operation => Of::Operation,
        ElementKind::Query => Of::Query,
        ElementKind::Requirement => Of::Requirement,
        ElementKind::Code => Of::CodeElement,
        ElementKind::Instance => Of::Instance,
        ElementKind::Slot => Of::InstanceValue,
        ElementKind::Preference => Of::Preference,
        ElementKind::Actor => Of::Actor,
        ElementKind::Right => Of::Right,
    }
}
