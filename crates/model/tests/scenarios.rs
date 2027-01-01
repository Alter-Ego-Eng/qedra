//! Scenarios (step 65h): how they are read and refused, changed by patches,
//! and lowered for the gate, which runs them (`lean/Qed/Gate/Scenarios.lean`,
//! `model/fixtures/gate/broken-scenarios.ir.json`).

use tuml::ir::Expr;

const LAMP: &str = "Model Lamps, version 1.\n\nA Lamp has:\n  - level: integer from 0 to 9, initially 0\n\nState machine Life for a Lamp:\n  - states: Off (initial), On\n  - inside On: Dim (initial), Bright\n  - on press with step (integer from 1 to 5), Off becomes On, then set the level to the step\n  - after 30 seconds, On becomes Off\n\nRequirement \"R-1 light\".\n> It gives light.\n";

const SCENARIO: &str = "\nScenario \"it goes off\" for a Lamp, checking \"R-1 light\":\n> By itself.\n  - on press with 2 as the step, then it is On and the level is equal to 2\n  - after 30 seconds, then it is Off\n    > Nobody touched it.\n";

fn model(scenario: &str) -> String {
    format!("{LAMP}{scenario}")
}

#[test]
fn a_scenario_is_printed_as_it_was_read() {
    let text = model(SCENARIO);
    let m = tuml::parse(&text).unwrap();
    assert_eq!(tuml::print(&m).unwrap(), text);
    let s = &m.scenarios[0];
    assert_eq!(
        (s.id.as_str(), s.name.as_str()),
        ("scenario.itGoesOff", "itGoesOff")
    );
    assert_eq!(s.checking, ["requirement.R-1 light"]);
    assert_eq!(s.steps[0].states, ["Lamp.Life.On"]);
    assert_eq!(s.steps[1].after, Some(30_000));
}

#[test]
fn what_a_scenario_cannot_say_is_refused_where_it_is_written() {
    for (from, to, said) in [
        ("\"R-1 light\":", "\"R-2 dark\":", "which does not exist"),
        (
            "on press with 2 as the step",
            "on pres with 2 as the step",
            "has no event \"pres\"",
        ),
        (
            "on press with 2 as the step",
            "on press",
            "needs a value for the step",
        ),
        (
            "2 as the step",
            "2 as the size",
            "has no parameter \"size\"",
        ),
        (
            "2 as the step",
            "2 as the step and 3 as the step",
            "has two values",
        ),
        (
            "2 as the step",
            "(1 plus 1) as the step",
            "never one computed from others",
        ),
        ("it is Off", "it is Gone", "has no state Gone"),
        (
            "  - on press with",
            "  - given the size is equal to 2\n  - on press with",
            "has no attribute \"size\"",
        ),
        ("for a Lamp, checking", "for a Lantern, checking", "Lantern"),
    ] {
        assert!(SCENARIO.contains(from), "{from}");
        let e = tuml::parse(&model(&SCENARIO.replacen(from, to, 1))).unwrap_err();
        assert!(e.to_string().contains(said), "{to}: {e}");
    }
    let twice = model(&format!("{SCENARIO}{SCENARIO}"));
    let e = tuml::parse(&twice).unwrap_err().to_string();
    assert!(e.contains("is already declared"), "{e}");
}

#[test]
fn patches_add_replace_and_remove_scenarios() {
    let apply = |text: &str, patch: &str| {
        let patch = format!("Patch for Lamps, version 1.\n\n{patch}");
        tuml::apply_all_with(text, &patch, &[]).map(|(m, _)| tuml::print(&m).unwrap())
    };
    let indented = |s: &str| -> String {
        let lines = s.trim().lines();
        lines.map(|l| format!("  {l}\n")).collect()
    };
    let added = apply(LAMP, &format!("Add:\n{}", indented(SCENARIO))).unwrap();
    assert_eq!(added, model(SCENARIO));
    let other = SCENARIO.replace("> By itself.", "> When it is left alone.");
    let replaced = apply(&added, &format!("Replace:\n{}", indented(&other))).unwrap();
    assert_eq!(replaced, model(&other));
    let removed = apply(&added, "Remove scenario \"it goes off\".\n").unwrap();
    assert_eq!(removed, LAMP);
    assert!(apply(LAMP, "Remove scenario \"it goes off\".\n").is_err());
    assert!(apply(&added, &format!("Add:\n{}", indented(SCENARIO))).is_err());
}

/// The gate runs the lowered machine: time that passes is its event, and a
/// state with states inside is any of them.
#[test]
fn time_and_inner_states_are_lowered_with_the_machine() {
    let m = tuml::lowering::lower(&tuml::parse(&model(SCENARIO)).unwrap());
    let steps = &m.scenarios[0].steps;
    assert_eq!(steps[0].states, ["Lamp.Life.Dim", "Lamp.Life.Bright"]);
    assert_eq!(
        (steps[1].event.as_str(), steps[1].after),
        ("timePasses", None)
    );
    assert_eq!(steps[1].args[0].value, Expr::IntLit { value: 30_000 });
}
