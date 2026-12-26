//! Kinds of texts (step 59): the catalogue `model/kinds/kinds.tuml`, shipped
//! with qed and read once, and the names models call them by (`email
//! address`). A model that names one gets it among its own formats, marked
//! as shipped, so that whoever reads the IR needs no catalogue.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use crate::ir::{Model, Parameter, TextFormat};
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
