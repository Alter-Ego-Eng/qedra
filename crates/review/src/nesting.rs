//! States inside others: what a change of one reaches (step 42a).

use qed_model::ir::{Model, State, StateMachine, Transition};

/// The machine that has the state, and the state.
fn found<'m>(m: &'m Model, id: &str) -> Option<(&'m StateMachine, &'m State)> {
    let mut machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
    machines.find_map(|sm| Some((sm, sm.states.iter().find(|s| s.id == id)?)))
}

/// The states around one, the innermost first.
pub fn around(m: &Model, id: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut next = found(m, id).and_then(|(_, s)| s.parent.clone());
    while let Some(p) = next.filter(|p| !out.contains(p)) {
        next = found(m, &p).and_then(|(_, s)| s.parent.clone());
        out.push(p);
    }
    out
}

/// The state whose action has this identifier (`Pump.Therapy[entering
/// Running]`), and whether it is that of leaving it.
pub fn state_of(m: &Model, action: &str) -> Option<(String, bool)> {
    let (machine, words) = action.strip_suffix(']')?.split_once('[')?;
    let (verb, name) = words.split_once(' ')?;
    let mut machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
    let sm = machines.find(|sm| sm.id == machine)?;
    let state = sm.states.iter().find(|s| s.name == name)?;
    Some((state.id.clone(), verb == "leaving"))
}

/// Whether a transition may enter the state `x`, or leave it.
fn crosses(m: &Model, t: &Transition, x: &str, leaving: bool) -> bool {
    let within = |id: &str, of: &str| id == of || around(m, id).iter().any(|p| p == of);
    // What is inside its source alone changes; nothing, when it stays there.
    if t.stays && (t.source == t.target || t.source == x || !within(x, &t.source)) {
        return false;
    }
    // From one state inside `x` to another, without leaving it.
    if t.source != x && t.target != x && within(&t.source, x) && within(&t.target, x) {
        return false;
    }
    if leaving {
        return within(&t.source, x) || within(x, &t.source);
    }
    // Entering a state goes on to its initial inner state.
    let mut target = Some(t.target.clone());
    let mut seen = 0;
    while let Some(id) = target {
        if within(&id, x) {
            return true;
        }
        seen += 1;
        target = found(m, &id)
            .and_then(|(_, s)| s.inner_initial.clone())
            .filter(|_| seen < 1000);
    }
    false
}

/// Whether a change of the state or the action `changed` reaches `traced`: a
/// state around it, the state whose action it is, or a transition that enters
/// or leaves that state.
pub fn reaches(m: &Model, changed: &str, traced: &str) -> bool {
    if let Some((state, leaving)) = state_of(m, changed) {
        let machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
        let mut all = machines.flat_map(|sm| &sm.transitions);
        return state == traced
            || around(m, &state).iter().any(|p| p == traced)
            || all.any(|t| t.id == traced && crosses(m, t, &state, leaving));
    }
    around(m, changed).iter().any(|p| p == traced)
}
