//! What is said of the flat machine made from states inside others (step
//! 42a), said of the sentences written: the gate and the generators judge
//! the transitions of the flat machine (`Pump.Therapy[Running->Alarmed on
//! occlusion] in Priming`), and a person reads `on occlusion, Running becomes
//! Alarmed`, or what a state does when it is entered or left when the value
//! at fault is set there.

use std::collections::BTreeMap;

use qed_model::ir::{Diagnostic, Model, Severity, StateMachine};
use qed_model::nested::{is_nested, written};
use qed_model::tuml::names::{last_segment, words};
use qed_model::tuml::syntax::action_words;

/// The diagnostics on the elements a person wrote, each problem once with
/// the places it was found in.
pub(crate) fn told(model: &Model, found: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let machines: Vec<&StateMachine> = model
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .filter(|sm| is_nested(sm))
        .collect();
    if machines.is_empty() {
        return found;
    }
    // How many transitions of the flat machine each written one makes.
    let mut made: BTreeMap<String, usize> = BTreeMap::new();
    for sm in &machines {
        for t in &qed_model::nested::flat(sm).transitions {
            *made.entry(written(&t.id).0.to_string()).or_default() += 1;
        }
    }
    let mut out: Vec<(Diagnostic, Vec<String>)> = Vec::new();
    for mut d in found {
        let (id, place) = written(&d.element);
        let (id, place) = (id.to_string(), place.trim().to_string());
        let of = machines
            .iter()
            .find(|sm| id.starts_with(&format!("{}[", sm.id)));
        if let Some(sm) = of {
            d.element = id;
            if let Some(action) = set_by(sm, &d) {
                d.element = action;
                d.hint = Some(
                    "what is done here is done in every state it is entered or left from: write a value that fits whatever it was, such as \"(… if …, otherwise …)\"".into(),
                );
            }
        }
        match out.iter_mut().find(|(x, _)| {
            (&x.element, &x.rule, &x.severity, &x.message, &x.hint)
                == (&d.element, &d.rule, &d.severity, &d.message, &d.hint)
        }) {
            Some((_, places)) => places.push(place),
            None => out.push((d, vec![place])),
        }
    }
    out.into_iter()
        // A warning of a transition that does what it says from another state
        // is none: the innermost comes first, as it should.
        .filter(|(d, places)| {
            d.severity == Severity::Error || made.get(&d.element).is_none_or(|n| places.len() >= *n)
        })
        .map(|(mut d, mut places)| {
            places.retain(|p| !p.is_empty());
            places.dedup();
            if !places.is_empty() {
                d.message = format!("{} ({})", d.message, places.join("; "));
            }
            d
        })
        .collect()
}

/// The action of a state that sets what the diagnostic of a transition is
/// about, when the transition itself does not set it and one action does.
fn set_by(sm: &StateMachine, d: &Diagnostic) -> Option<String> {
    let t = sm.transitions.iter().find(|t| t.id == d.element)?;
    // The attribute a message starts with: `the stops may become 101`.
    let about = |attr: &str| {
        let name = format!("the {}", words(last_segment(attr)));
        d.message
            .strip_prefix(&name)
            .is_some_and(|rest| rest.starts_with(' '))
    };
    if t.effect.iter().any(|a| about(&a.target)) || t.updates.iter().any(|u| about(&u.target)) {
        return None;
    }
    let mut found = Vec::new();
    for s in &sm.states {
        for (leaving, action) in [(false, &s.entry), (true, &s.exit)] {
            let sets = action.as_ref().is_some_and(|a| {
                a.effect.iter().any(|x| about(&x.target))
                    || a.updates.iter().any(|x| about(&x.target))
            });
            if sets {
                found.push(format!("{}[{}]", sm.id, action_words(leaving, &s.name)));
            }
        }
    }
    match found.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}
