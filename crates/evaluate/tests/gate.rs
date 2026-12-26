//! Back to back with the gate: on facts that are known, a rule holds or
//! fails as `Qed.InstanceGate.eval` says, wherever that gives a value. Every
//! model of the repository, on the objects it writes and on objects made at
//! random; the gate reads the model lowered, the evaluator as written.
//!
//! Needs `qed-check` (`QED_CHECK`, or the in-tree build); skipped without.

mod common;

use std::collections::BTreeMap;
use std::process::Command;

use common::{Random, facts, gate, instances, models, population, written};
use qed_evaluate::{Options, Program, World};
use qed_model::ir::{Model, Preference};
use qed_model::library::{Cause, Judgement, Outcome};
use serde::Deserialize;

#[derive(Deserialize)]
struct Told {
    element: String,
    instance: String,
    result: String,
}

/// The rules of a model as preferences, which the gate evaluates one by one.
fn asked(m: &Model) -> Vec<Preference> {
    let mut out = m.preferences.clone();
    for c in &m.classes {
        for r in &c.invariants {
            out.push(Preference {
                id: r.id.clone(),
                name: r.id.clone(),
                class: c.id.clone(),
                condition: r.expr.clone(),
                weight: 1,
                applies: None,
                conflicts: Vec::new(),
                source: "a rule".into(),
                fix: Vec::new(),
                description: None,
            });
        }
    }
    out
}

fn told(gate: &std::path::Path, m: &Model, name: &str) -> BTreeMap<(String, String), String> {
    let mut m = m.clone();
    m.preferences = asked(&m);
    let lowered = qed_model::lowering::lower(&m);
    let file = std::env::temp_dir().join(format!("qed-evaluate-{}-{name}", std::process::id()));
    std::fs::write(&file, serde_json::to_string(&lowered).unwrap()).unwrap();
    let out = Command::new(gate)
        .arg("--evaluate")
        .arg(&file)
        .output()
        .unwrap();
    std::fs::remove_file(&file).unwrap();
    assert!(
        out.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let all: Vec<Told> = serde_json::from_slice(&out.stdout).unwrap();
    all.into_iter()
        .map(|t| ((t.instance, t.element), t.result))
        .collect()
}

/// How often each answered, and both.
#[derive(Default, Debug)]
struct Counts {
    holds: usize,
    fails: usize,
    gate_only: usize,
    here_only: usize,
    neither: usize,
}

fn compare(
    name: &str,
    said: &[Judgement],
    told: &BTreeMap<(String, String), String>,
    counts: &mut Counts,
) {
    for j in said {
        let Some(gate) = told.get(&(j.object.clone(), j.element.clone())) else {
            panic!(
                "{name}: the gate does not evaluate {} on {}",
                j.element, j.object
            );
        };
        let here = match j.outcome {
            Outcome::Holds => "holds",
            Outcome::Fails => "fails",
            Outcome::NotApplicable => "not applicable",
            Outcome::Undecided => "unevaluated",
        };
        match (here, gate.as_str()) {
            ("unevaluated", "unevaluated") => counts.neither += 1,
            ("unevaluated", _) => {
                // Only for facts that do not fit, which the gate reads.
                assert!(
                    j.reasons.iter().all(|r| r.cause == Cause::Unfit),
                    "{name}: {} on {}: the gate says {gate}, here {:?}",
                    j.element,
                    j.object,
                    j.reasons
                );
                counts.gate_only += 1;
            }
            (_, "unevaluated") => counts.here_only += 1,
            (here, gate) => {
                assert_eq!(here, gate, "{name}: {} on {}: {j:?}", j.element, j.object);
                *(if gate == "fails" {
                    &mut counts.fails
                } else {
                    &mut counts.holds
                }) += 1;
            }
        }
    }
}

#[test]
fn known_facts_give_what_the_gate_says() {
    common::deep(compare_all);
}

fn compare_all() {
    let Some(gate) = gate() else {
        eprintln!("skipped: there is no qed-check");
        return;
    };
    let mut counts = Counts::default();
    for (i, (name, model)) in models().into_iter().enumerate() {
        let program = Program::new(model.clone());
        let file = format!("{i}.json");
        if !model.instances.is_empty() {
            let world = World::of_instances(&program, &model.instances);
            let said = world.judge(Options::default());
            compare(&name, &said, &told(&gate, &model, &file), &mut counts);
        }
        if asked(&model).is_empty() {
            continue;
        }
        let w = written(&model);
        for seed in 1..=6 {
            let mut r = Random(seed * 7919 + i as u64);
            let made = population(&model, &w, 3, &mut r);
            let mut m = model.clone();
            m.instances = instances(&model, &made);
            let told = told(&gate, &m, &file);
            // As instances of the model, and as the facts of a program.
            let world = World::of_instances(&program, &m.instances);
            compare(&name, &world.judge(Options::default()), &told, &mut counts);
            let world = World::of_facts(&program, &facts(&made), true).unwrap();
            compare(&name, &world.judge(Options::default()), &told, &mut counts);
        }
    }
    eprintln!("{counts:?}");
    // The comparison is not empty.
    assert!(counts.holds > 4_000 && counts.fails > 2_000, "{counts:?}");
}

/// What reads a value that is absent: the same as the gate where it answers;
/// it gives no answer for an order, which does not hold here.
#[test]
fn what_is_absent_compares_the_same() {
    let Some(gate) = gate() else {
        eprintln!("skipped: there is no qed-check");
        return;
    };
    let rules = [
        ("eq", "the size is equal to 3"),
        ("ne", "the size is not equal to 3"),
        ("lt", "the size is less than 3"),
        ("ge", "the size is at least 3"),
        ("flipped", "3 is at most the size"),
        (
            "guarded",
            "the kept is equal to false or (the size is present and the size is at least 3)",
        ),
        ("negated", "not (the size is at least 3)"),
    ];
    let mut text = "Model M, version 1.\n\nA Thing has:\n  - size: optional integer from 0 to 9\n  - kept: boolean, initially false\n".to_string();
    for (name, rule) in rules {
        text += &format!("\nRule \"{name}\" for a Thing:\n  {rule}.\n");
    }
    text += "\nThe Thing Bare has:\n  - kept: true\n\nThe Thing Full has:\n  - size: 5\n";
    let model = qed_model::tuml::parse(&text).unwrap();
    let program = Program::new(model.clone());
    let said = World::of_instances(&program, &model.instances).judge(Options::default());
    let mut counts = Counts::default();
    compare(
        "absent",
        &said,
        &told(&gate, &model, "absent.json"),
        &mut counts,
    );
    // On `Bare`: the three orders, the one guarded and the one negated.
    assert_eq!((counts.here_only, counts.neither), (5, 0), "{counts:?}");
    let held: Vec<&str> = said
        .iter()
        .filter(|j| j.object == "Bare" && j.outcome == Outcome::Holds)
        .map(|j| j.name.as_str())
        .collect();
    assert_eq!(held, ["ne", "negated"]);
}
