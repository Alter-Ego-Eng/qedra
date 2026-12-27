//! What conformance tests show of a requirement.

use std::collections::BTreeSet;

use qed_model::ir::{Model, Requirement};

/// What of a requirement tests of the behaviour exercise.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Evidence {
    /// The transitions that must fire, by identifier.
    pub transitions: BTreeSet<String>,
    /// Whether a rule, a value or a query meets it, which is checked after
    /// every step.
    pub every_step: bool,
}

/// The evidence that conformance tests give for a requirement of a model.
pub fn evidence(model: &Model, r: &Requirement) -> Evidence {
    let mut out = Evidence::default();
    for id in &r.satisfied_by {
        let mut found = false;
        for c in &model.classes {
            let Some(sm) = &c.statemachine else { continue };
            for t in &sm.transitions {
                let of = [&t.id, &sm.id, &c.id, &t.source, &t.target];
                if of.contains(&id) {
                    out.transitions.insert(t.id.clone());
                    found = true;
                }
            }
            found |= sm.id == *id || c.id == *id || sm.states.iter().any(|x| x.id == *id);
        }
        out.every_step |= !found;
    }
    out
}
