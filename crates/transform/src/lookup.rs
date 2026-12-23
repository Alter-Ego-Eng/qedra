//! Indexes made once per run, so that a run looks names up at every step
//! instead of searching for them.

use std::collections::HashMap;

use qed_model::ir::{Class, Model};

/// The classes of a metamodel by name.
pub(crate) type Classes<'a> = HashMap<&'a str, &'a Class>;

/// The classes of each metamodel by name; the first of a name wins, as a
/// search from the start would find.
pub(crate) fn classes<'a>(models: &[&'a Model]) -> Vec<Classes<'a>> {
    models
        .iter()
        .map(|m| {
            let mut by_name = HashMap::new();
            for c in &m.classes {
                by_name.entry(c.name.as_str()).or_insert(c);
            }
            by_name
        })
        .collect()
}
