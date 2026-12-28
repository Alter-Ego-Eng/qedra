//! What a patch removes from a state machine: a state with all that is inside
//! it, what a state does, or a transition.

use super::super::Error;
use super::super::names::{camel, move_words, trigger_words};
use super::super::syntax::{self, Decl, Ident, MachineItem, StateDecl};
use super::list;

pub(super) fn remove_from_machine(decl: &mut Decl, item: &MachineItem) -> Result<(), Error> {
    let Decl::StateMachine {
        name,
        states,
        actions,
        transitions,
        ..
    } = decl
    else {
        unreachable!()
    };
    match item {
        MachineItem::State(s) => {
            let Some(k) = states.iter().position(|o| o.name.text == s.text) else {
                let names = states.iter().map(|o| o.name.text.clone());
                return Err(not_found_state(s, &name.text, names));
            };
            states.remove(k);
            // The states inside it go with it, and so do theirs. Neither
            // transitions nor what a state does can exist without the state.
            let mut gone = vec![s.text.clone()];
            let mut i = 0;
            while let Some(around) = gone.get(i).cloned() {
                i += 1;
                states.retain(|o| {
                    let inside = o.container.as_ref().is_some_and(|c| c.text == around);
                    if inside {
                        gone.push(o.name.text.clone());
                    }
                    !inside
                });
            }
            transitions
                .retain(|t| !gone.contains(&t.source.text) && !gone.contains(&t.target.text));
            actions.retain(|a| !gone.contains(&a.state.text));
        }
        MachineItem::Action { leaving, state } => {
            let wanted = syntax::action_words(*leaving, &state.text);
            let Some(k) = actions.iter().position(|a| a.words() == wanted) else {
                let names = actions.iter().map(|a| format!("\"{}\"", a.words()));
                return Err(Error::at(
                    state.pos,
                    format!(
                        "{} says nothing for \"{wanted}\"; it says what is done for: {}",
                        name.text,
                        list(names)
                    ),
                ));
            };
            actions.remove(k);
        }
        MachineItem::Transition {
            event,
            way,
            source,
            target,
            pos,
        } => {
            let key = (camel(&event.words), *way, &source.text, &target.text);
            let Some(k) = transitions.iter().position(|o| {
                (
                    camel(&o.event.words),
                    o.way(),
                    &o.source.text,
                    &o.target.text,
                ) == key
            }) else {
                let names = transitions.iter().map(|o| {
                    format!(
                        "\"{}, {}\"",
                        trigger_words(&camel(&o.event.words), o.way()),
                        move_words(&o.source.text, &o.target.text, o.way())
                    )
                });
                return Err(Error::at(
                    *pos,
                    format!(
                        "{} has no transition \"{}, {}\"; its transitions are: {}",
                        name.text,
                        trigger_words(&camel(&event.words), *way),
                        move_words(&source.text, &target.text, *way),
                        list(names)
                    ),
                ));
            };
            transitions.remove(k);
        }
    }
    Ok(())
}

/// Whether the states of the machine itself are given, not only some inside
/// others.
pub(super) fn own_states(states: &[StateDecl]) -> bool {
    states.iter().any(|s| s.container.is_none())
}

fn not_found_state(s: &Ident, machine: &str, names: impl Iterator<Item = String>) -> Error {
    Error::at(
        s.pos,
        format!(
            "{} is not a state of {machine}; its states are: {}",
            s.text,
            list(names)
        ),
    )
}
