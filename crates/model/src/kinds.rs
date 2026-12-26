//! Kinds of texts (step 59): the catalogue `model/kinds/kinds.tuml`, shipped
//! with qed and read once, and the names models call them by (`email
//! address`). A model that names one gets it among its own formats, marked
//! as shipped, so that whoever reads the IR needs no catalogue.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use crate::ir::{Model, Parameter, Pattern, TextFormat};
use crate::naming;

static CATALOGUE: LazyLock<Vec<TextFormat>> = LazyLock::new(|| {
    let model = crate::tuml::parse(include_str!("../../../model/kinds/kinds.tuml"))
        .expect("the catalogue of kinds parses");
    let mut kinds = model.formats;
    for k in &mut kinds {
        k.shipped = true;
    }
    kinds
});

/// The kinds shipped with qed, in the order of the catalogue.
pub fn shipped() -> &'static [TextFormat] {
    &CATALOGUE
}

/// The name of a kind as models write it: `EmailAddress` is `email address`.
pub fn words(name: &str) -> String {
    naming::words(&naming::camel(name))
}

/// Whether `written` is the kind's name or another name of it.
pub fn is_called(kind: &TextFormat, written: &str) -> bool {
    std::iter::once(&kind.name)
        .chain(&kind.synonyms)
        .any(|n| words(n) == written)
}

/// The parameters of a model, wherever they are declared, each with the id
/// of its transition, rule, operation (its result last) or query.
pub fn sited_parameters(model: &Model) -> impl Iterator<Item = (&String, &Parameter)> {
    let machines = model.classes.iter().filter_map(|c| c.statemachine.as_ref());
    let events = machines
        .flat_map(|m| &m.transitions)
        .flat_map(|t| t.event.params.iter().map(|p| (&t.id, p)));
    let rules = model
        .classes
        .iter()
        .flat_map(|c| &c.invariants)
        .flat_map(|i| i.params.iter().map(|p| (&i.id, p)));
    let operations = model
        .operations
        .iter()
        .flat_map(|o| o.params.iter().chain([&o.result]).map(|p| (&o.id, p)));
    let queries = model
        .queries
        .iter()
        .flat_map(|q| q.params.iter().map(|p| (&q.id, p)));
    events.chain(rules).chain(operations).chain(queries)
}

/// The shipped kinds `model` names and does not declare, added after its own.
pub(crate) fn add_shipped(model: &mut Model) {
    let named: BTreeSet<&str> = model
        .classes
        .iter()
        .flat_map(|c| &c.attrs)
        .filter_map(|a| a.named_kind.as_ref())
        .chain(sited_parameters(model).filter_map(|(_, p)| p.named_kind.as_ref()))
        .map(|k| k.kind.as_str())
        .collect();
    if named.is_empty() {
        return;
    }
    let used: Vec<TextFormat> = shipped()
        .iter()
        .filter(|k| named.contains(k.id.as_str()) && !model.formats.iter().any(|f| f.id == k.id))
        .cloned()
        .collect();
    model.formats.extend(used);
}

/// The lengths of a class's texts, stated: outside its own model, whose
/// text maximum is not another's.
pub(crate) fn state_lengths(class: &mut crate::ir::Class) {
    for a in &mut class.attrs {
        // Where a kind says no length, the value's becomes its own.
        if let Some(k) = &mut a.named_kind {
            k.own_length |= a.default_length;
        }
        a.default_length = false;
    }
    let events = class
        .statemachine
        .iter_mut()
        .flat_map(|m| &mut m.transitions);
    let events = events.flat_map(|t| &mut t.event.params);
    let rules = class.invariants.iter_mut().flat_map(|i| &mut i.params);
    events.chain(rules).for_each(state_length);
}

pub(crate) fn state_length(p: &mut Parameter) {
    if let Some(k) = &mut p.named_kind {
        k.own_length |= p.default_length;
    }
    p.default_length = false;
}

/// The fewest characters a text the pattern matches has.
pub fn shortest(p: &Pattern) -> i64 {
    match p {
        Pattern::PatternText { text } => text.chars().count() as i64,
        Pattern::PatternCharacters { .. } => 1,
        Pattern::PatternRepeat {
            pattern, minimum, ..
        } => minimum.max(&0) * shortest(pattern),
        Pattern::PatternSequence { parts } => parts.iter().map(shortest).sum(),
        Pattern::PatternChoice { choices } => choices.iter().map(shortest).min().unwrap_or(0),
    }
}

/// The most characters a text the pattern matches has; `None`: no limit.
pub fn longest(p: &Pattern) -> Option<i64> {
    match p {
        Pattern::PatternText { text } => Some(text.chars().count() as i64),
        Pattern::PatternCharacters { .. } => Some(1),
        Pattern::PatternRepeat {
            pattern, maximum, ..
        } => match (maximum, longest(pattern)) {
            (_, Some(0)) => Some(0),
            (Some(m), Some(l)) => Some(m * l),
            _ => None,
        },
        Pattern::PatternSequence { parts } => parts.iter().map(longest).sum(),
        Pattern::PatternChoice { choices } => choices
            .iter()
            .map(longest)
            .try_fold(0, |a, b| Some(a.max(b?))),
    }
}
