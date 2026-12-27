//! States inside other states and what states do when they are entered and
//! left (step 42a): read, printed back, changed by patches, and made flat.
//! What the flat machine means is proved in Lean (`lean/Qed/NestedProof.lean`);
//! `scripts/check-ir-agreement.sh` compares the two lowerings.

use tuml::ir::{Expr, Model, StateMachine};
use tuml::{lowering, nested};

const INFUSION: &str = include_str!("../../../model/fixtures/infusion.tuml");

fn machine(m: &Model) -> &StateMachine {
    m.classes
        .iter()
        .find_map(|c| c.statemachine.as_ref())
        .unwrap()
}

const HEAD: &str = "Model Lamp, version 1.\n\nA Lamp has:\n  - level: integer from 0 to 10, initially 0\n  - warm: boolean, initially false\n  - marks: list of at most 4 integer from 0 to 9\n\nState machine Light for a Lamp:\n  - states: Off (initial), On\n  - inside On: Dim (initial), Bright\n  - on press, Off becomes On\n  - on press, On becomes Off\n";

fn with(line: &str) -> String {
    format!("{HEAD}  - {line}\n")
}

fn lamp(line: &str) -> Model {
    tuml::parse(&with(line)).unwrap()
}

fn error(line: &str) -> String {
    tuml::parse(&with(line)).unwrap_err().to_string()
}

#[test]
fn the_canonical_form_round_trips() {
    let m = tuml::parse(INFUSION).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), INFUSION);
}

/// The lines after `states:` come in any order, and print in one.
#[test]
fn the_order_written_is_no_matter() {
    let a = lamp("entering Bright, set the level to 9");
    let written = with("entering Bright, set the level to 9");
    let (head, rest) = written.split_once("  - inside On").unwrap();
    let (inside, rest) = rest.split_once('\n').unwrap();
    let moved = format!("{head}{rest}  - inside On{inside}\n");
    assert_eq!(tuml::parse(&moved).unwrap(), a);
    let printed = tuml::print(&a).unwrap();
    let at = |t: &str| printed.find(t).unwrap_or_else(|| panic!("{t}\n{printed}"));
    assert!(at("- inside On") < at("- entering Bright"));
    assert!(at("- entering Bright") < at("- on press"));
}

#[test]
fn states_nest_in_order_with_their_parents_first() {
    let m = lamp("inside Bright: White (initial), Red");
    let names: Vec<&str> = machine(&m).states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Off", "On", "Dim", "Bright", "White", "Red"]);
    let red = &machine(&m).states[5];
    assert_eq!(red.parent.as_deref(), Some("Lamp.Light.Bright"));
}

#[test]
fn mistakes_are_said_where_they_are() {
    assert!(error("inside Glowing: A (initial)").contains("unknown state Glowing"));
    assert!(
        error("inside Dim: A, B").contains("mark the state inside Dim it starts in as (initial)")
    );
    let again = tuml::parse(&HEAD.replace("Dim (initial), Bright", "Dim (initial), Bright, Off"));
    let again = again.unwrap_err().to_string();
    assert!(again.contains("Off is listed twice"), "{again}");
    let e = error("entering On, set the glow to 1");
    assert!(e.contains("Lamp has no attribute \"glow\""), "{e}");
    let twice = error("entering On, set the level to 1\n  - entering On, set the warm to true");
    assert!(twice.contains("written twice"), "{twice}");
    let timed = error("after 5 seconds, On stays");
    assert!(
        timed.contains("a timed transition leaves its source"),
        "{timed}"
    );
    let finished = error("when finished, On stays");
    assert!(finished.contains("say which state follows"), "{finished}");
    let around =
        tuml::parse(&HEAD.replace("- states: Off (initial), On", "- states: Off (initial)"));
    assert!(around.unwrap_err().to_string().contains("unknown state On"));
    let itself = tuml::parse(&with("inside A: B (initial)\n  - inside B: A (initial)"));
    assert!(itself.unwrap_err().to_string().contains("is inside itself"));
}

#[test]
fn identifiers_say_what_a_transition_does_to_its_source() {
    let m = lamp(
        "on hold, On stays, then set the level to 3\n  - on dim, On stays and moves to Dim\n  - when finished, Dim becomes Bright if the level is greater than 5",
    );
    let ids: Vec<&str> = machine(&m)
        .transitions
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(
        ids[2..],
        [
            "Lamp.Light[On stays on hold]",
            "Lamp.Light[On stays->Dim on dim]",
            "Lamp.Light[Dim->Bright when finished]"
        ]
    );
}

/// The flat machine: the innermost states, a transition of the state around
/// from each, and none where the state inside always takes the event.
#[test]
fn a_transition_of_the_state_around_happens_in_each_inside() {
    let m = lamp("on press, Bright becomes Dim");
    let f = nested::flatten(&m);
    let sm = machine(&f);
    let names: Vec<&str> = sm.states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Off", "Dim", "Bright"]);
    let ids: Vec<&str> = sm.transitions.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "Lamp.Light[Off->On on press]",
            "Lamp.Light[On->Off on press] in Dim",
            "Lamp.Light[Bright->Dim on press]",
        ]
    );
    assert_eq!(sm.transitions[0].target, "Lamp.Light.Dim");
    assert!(!nested::is_nested(sm));
    assert_eq!(
        nested::written("Lamp.Light[On->Off on press] in Dim"),
        ("Lamp.Light[On->Off on press]", " in Dim")
    );
}

/// Values set by one action are read by the next, written in terms of the
/// values before the event.
#[test]
fn actions_read_what_those_before_them_set() {
    let m = lamp(
        "leaving Dim, set the level to the level plus 1\n  - on boost, Dim becomes Bright if the level is less than 5, then set the level to the level times 2\n  - entering Bright, set the level to the level minus 1 and set the warm to true",
    );
    let f = nested::flatten(&m);
    let t = machine(&f)
        .transitions
        .iter()
        .find(|t| t.id == "Lamp.Light[Dim->Bright on boost]")
        .unwrap();
    let said: Vec<String> = t
        .effect
        .iter()
        .map(|a| format!("{}: {}", a.target, tuml::value_text(&a.value).unwrap()))
        .collect();
    assert_eq!(
        said,
        [
            "Lamp.level: (the level plus 1) times 2 minus 1",
            "Lamp.warm: true"
        ]
    );
    // The condition reads the values from before the event.
    assert_eq!(
        tuml::condition_text(t.guard.as_ref().unwrap()).unwrap(),
        "the level is less than 5"
    );
}

/// What is finished goes on in the same event; where no condition holds,
/// the object rests.
#[test]
fn finished_states_go_on_in_the_same_event() {
    let m = lamp(
        "on up, Dim becomes Bright, then set the level to 7\n  - when finished, Bright becomes Off if the level is greater than 5",
    );
    let f = nested::flatten(&m);
    let ids: Vec<&str> = machine(&f)
        .transitions
        .iter()
        .filter(|t| t.event.name == "up")
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "Lamp.Light[Dim->Bright on up]",
            "Lamp.Light[Dim->Bright on up], then Bright becomes Off"
        ]
    );
    // Without a condition the state is passed, and no object rests in it.
    let m = lamp("on up, Dim becomes Bright\n  - when finished, Bright becomes Off");
    let f = nested::flatten(&m);
    assert!(machine(&f).states.iter().all(|s| s.name != "Bright"));
}

#[test]
fn a_new_object_has_done_what_entering_its_first_state_does() {
    let m = lamp("entering Off, set the level to 4");
    let f = nested::flatten(&m);
    let level = &f.classes[0].attrs[0];
    assert_eq!(level.initial, Some(Expr::IntLit { value: 4 }));
}

/// Each state that holds others and is waited for keeps its own time.
#[test]
fn a_state_with_states_inside_keeps_its_own_time() {
    let m = lamp("after 10 minutes, On becomes Off\n  - after 5 seconds, Bright becomes Dim");
    let f = lowering::lower(&m);
    let counters: Vec<&str> = f.classes[0]
        .attrs
        .iter()
        .filter(|a| a.name.starts_with("timeIn"))
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(counters, ["timeInOn", "timeInState"]);
    let sm = machine(&f);
    // From Bright to Dim, the time in On goes on, and that in the state
    // starts again.
    let t = sm
        .transitions
        .iter()
        .find(|t| t.id == "Lamp.Light[Bright->Dim after 5 seconds]")
        .unwrap();
    let set = |name: &str| {
        let a = t.effect.iter().find(|a| a.target == name).unwrap();
        tuml::value_text(&a.value).unwrap()
    };
    assert_eq!(set("Lamp.timeInState"), "0");
    assert!(set("Lamp.timeInOn").contains("plus the elapsed"));
}

#[test]
fn patches_add_and_remove_nested_elements() {
    let base = with("entering Bright, set the level to 9");
    let patch = |ops: &str| tuml::apply(&base, &format!("Patch for Lamp, version 1.\n\n{ops}"));
    let added = patch("Add:\n  State machine Light for a Lamp:\n    - inside On: Blinking\n    - leaving On, set the level to 0\n    - on blink, On stays and moves to Blinking\n").unwrap();
    assert!(
        machine(&added)
            .states
            .iter()
            .any(|s| s.name == "Blinking" && s.parent.is_some())
    );
    assert!(machine(&added).states[1].exit.is_some());
    let removed =
        patch("Remove from state machine Light for a Lamp:\n  - entering Bright\n").unwrap();
    assert!(machine(&removed).states.iter().all(|s| s.entry.is_none()));
    // A state goes with the states inside it and what names them.
    let off = patch("Remove from state machine Light for a Lamp:\n  - state On\n").unwrap();
    assert_eq!(machine(&off).states.len(), 1);
    assert!(machine(&off).transitions.is_empty());
    let twice = patch(
        "Add:\n  State machine Light for a Lamp:\n    - entering Bright, set the level to 1\n",
    );
    assert!(
        twice
            .unwrap_err()
            .to_string()
            .contains("already says what is done")
    );
    let second =
        patch("Add:\n  State machine Light for a Lamp:\n    - inside On: Third (initial)\n");
    assert!(
        second
            .unwrap_err()
            .to_string()
            .contains("On already has an initial state")
    );
}

#[test]
fn a_model_without_nested_machines_is_unchanged() {
    let m = tuml::parse(include_str!("../../../model/domain/pump.tuml")).unwrap();
    assert_eq!(nested::flatten(&m), m);
}

/// Two changes merge by element: one side adds a state of the machine and
/// what Bright does, the other a state inside On.
#[test]
fn changes_of_both_sides_merge_by_element() {
    let base = with("on dim, On stays and moves to Dim");
    let ours = base.replace("Off (initial), On", "Off (initial), On, Broken")
        + "  - entering Bright, set the level to 9\n  - on hit, On becomes Broken\n";
    let theirs = base.replace("Dim (initial), Bright", "Dim (initial), Bright, Blinking")
        + "  - on blink, On stays and moves to Blinking\n";
    let m = tuml::merging::merge(&base, &ours, &theirs, &[]).unwrap();
    assert!(m.conflicts.is_empty(), "{}", m.text);
    let read = tuml::parse(&m.text).unwrap();
    assert_eq!(read, m.model);
    let names: Vec<&str> = machine(&read)
        .states
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, ["Off", "On", "Broken", "Dim", "Bright", "Blinking"]);
    assert_eq!(machine(&read).transitions.len(), 5);
}

/// A value that each action doubles, in states nested deep: measured without
/// writing it out.
#[test]
fn growth_is_measured_without_writing_the_values() {
    let deep = |n: usize| {
        let mut t = String::from(
            "Model M, version 1.\n\nA Box has:\n  - x: integer from 0 to 1, initially 0\n\nState machine S for a Box:\n  - states: Off (initial), S0\n",
        );
        for i in 0..n {
            t += &format!("  - inside S{i}: S{} (initial)\n", i + 1);
            t += &format!("  - entering S{i}, set the x to the x times the x\n");
        }
        t + "  - on go, Off becomes S0\n"
    };
    let small = tuml::parse(&deep(3)).unwrap();
    assert!(nested::growth(&small, 1_000_000) < 100);
    let large = tuml::parse(&deep(40)).unwrap();
    assert!(nested::growth(&large, 1_000_000) > 1_000_000);
}
