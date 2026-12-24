//! The simulator and the procedure interpreter back to back with Lean
//! (step 56e): on every model of the repository with a class that a
//! fixed-size target holds, the tests derived from the model are run by
//! the ports ([`Sim::fire`], [`Sim::perform`]) and by the Lean semantics
//! (`Qed.Refinement.fire` and `perform`, through `qed-check --interpret`),
//! from the same object, arguments and answers: the outcome, the object
//! after and the transition taken must be the same at every step.
//!
//! Every call is also checked against the port's contract
//! (`model/self/interpreters.tuml`), whose rules the self cartridge
//! generates.
//!
//! Needs the Lean gate (`QED_CHECK`, or the in-tree build); the comparison
//! is skipped without it, the contract checks are not.

use std::path::{Path, PathBuf};
use std::process::Command;

use qed_model::interpreters::Firing;
use qed_model::tuml;
use qed_sim::{Limits, Sim, port, suite};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn models(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            models(&p, out);
        } else if p.extension().is_some_and(|x| x == "tuml") {
            out.push(p);
        }
    }
}

const LIMITS: Limits = Limits {
    states: 200,
    tests: 200,
    combinations: 32,
    search: 1_000,
    walks: 20,
    walk_length: 30,
    seed: 7,
};

fn gate() -> Option<PathBuf> {
    let g = std::env::var("QED_CHECK")
        .ok()
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(ROOT).join("lean/.lake/build/bin/qed-check"));
    g.exists().then_some(g)
}

/// The calls of one class: each step of each derived test, from the object
/// the machine reached, as the machine ran it and as its procedure did.
fn calls(sim: &Sim<'_>) -> Vec<(Firing, Option<Firing>)> {
    let procedures = sim.procedures().ok();
    let mut out = Vec::new();
    for test in suite(sim, LIMITS).tests {
        let (_, mut obj) = sim.init();
        for step in &test {
            let fired = sim.fire(&obj, step);
            let by_machine = sim.firing(&obj, step, None, &fired);
            let by_procedure = procedures.as_ref().map(|ps| {
                let p = &ps[step.event];
                sim.firing(&obj, step, Some(p), &sim.perform(p, &obj, step))
            });
            out.push((by_machine, by_procedure));
            obj = fired.1;
        }
    }
    out
}

/// The procedures of the class as the transformation written in qed makes
/// them, before a target's rewrites (loops, positions), which lie outside
/// the Lean semantics: those the Lean procedure gate compares with its
/// own. The port runs the rewritten ones, as the C target prints them.
fn transformed(
    model: &qed_model::ir::Model,
    sim: &Sim<'_>,
) -> Vec<qed_model::procedure::Procedure> {
    qed_cartridge_api::procedure::transformed(model, qed_cartridge_api::targets::c())
        .ok()
        .and_then(|p| {
            p.machines
                .into_iter()
                .find(|m| m.class == sim.class().class.id)
        })
        .map(|m| m.procedures)
        .unwrap_or_default()
}

/// What Lean gives for the calls: for each, `fire` and `perform`.
fn lean(
    gate: &Path,
    model: &qed_model::ir::Model,
    sim: &Sim<'_>,
    firings: &[Firing],
) -> Vec<serde_json::Value> {
    let input = serde_json::json!({
        "model": model,
        "procedures": transformed(model, sim),
        "firings": firings,
    });
    let file = std::env::temp_dir().join(format!(
        "qed-sim-lean-{}-{}.json",
        std::process::id(),
        sim.name()
    ));
    std::fs::write(&file, serde_json::to_vec(&input).unwrap()).unwrap();
    let out = Command::new(gate)
        .arg("--interpret")
        .arg(&file)
        .output()
        .unwrap();
    // `QED_KEEP_CALLS=DIR` keeps the calls, to run them again by hand.
    if let Some(dir) = std::env::var_os("QED_KEEP_CALLS") {
        let name = format!("{}-{}.json", model.name, sim.name());
        std::fs::copy(&file, Path::new(&dir).join(name)).unwrap();
    }
    let _ = std::fs::remove_file(&file);
    assert!(
        out.status.success(),
        "qed-check --interpret failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Where Lean's call differs from the port's: outcome, object or transition.
fn differs(port: &Firing, lean: &serde_json::Value) -> Option<String> {
    let lean: Firing = match serde_json::from_value(lean.clone()) {
        Ok(f) => f,
        Err(e) => return Some(format!("Lean gave no call ({e}): {lean}")),
    };
    (port.outcome != lean.outcome
        || port.finish != lean.finish
        || port.transition != lean.transition)
        .then(|| {
            format!(
                "port {:?} {:?} {:?}, Lean {:?} {:?} {:?}",
                port.outcome,
                port.transition,
                port.finish,
                lean.outcome,
                lean.transition,
                lean.finish
            )
        })
}

#[test]
fn the_interpreters_agree_with_lean_on_every_model() {
    let gate = gate();
    if gate.is_none() {
        eprintln!("qed-check not built: the comparison with Lean is skipped");
    }
    let mut files = Vec::new();
    for dir in ["model/domain", "model/fixtures", "model/sessions"] {
        models(&Path::new(ROOT).join(dir), &mut files);
    }
    let (mut classes, mut steps, mut performed, mut procedures) = (0, 0, 0, 0);
    let mut differences = Vec::new();
    for f in &files {
        let Ok(model) = tuml::parse(&std::fs::read_to_string(f).unwrap()) else {
            continue;
        };
        let model = qed_model::lowering::lower(&model);
        let Ok(sims) = Sim::classes(&model) else {
            continue;
        };
        for sim in &sims {
            let calls = calls(sim);
            // Every call meets the contract (also asserted by the ports
            // themselves in debug builds).
            for (machine, procedure) in &calls {
                for c in std::iter::once(machine).chain(procedure) {
                    assert!(port::unmet(c).is_empty(), "{}: {c:?}", f.display());
                    assert_eq!(port::broken(c), Ok(()), "{}: {c:?}", f.display());
                }
            }
            classes += 1;
            let Some(gate) = &gate else { continue };
            let firings: Vec<Firing> = calls.iter().map(|(m, _)| m.clone()).collect();
            let answers = lean(gate, &model, sim, &firings);
            assert_eq!(answers.len(), calls.len(), "{}", f.display());
            for ((machine, procedure), lean) in calls.iter().zip(&answers) {
                steps += 1;
                if let Some(d) = differs(machine, &lean["fire"]) {
                    differences.push(format!("{} {} fire: {d}", f.display(), sim.name()));
                }
                // The procedure interpreter agrees with the model's
                // semantics, and with the procedure's when Lean has it.
                if let Some(p) = procedure {
                    performed += 1;
                    if let Some(d) = differs(p, &lean["fire"]) {
                        differences.push(format!("{} {} perform: {d}", f.display(), sim.name()));
                    }
                    if lean["perform"].is_null() {
                        continue;
                    }
                    procedures += 1;
                    if let Some(d) = differs(p, &lean["perform"]) {
                        differences.push(format!(
                            "{} {} perform (Lean's procedure): {d}",
                            f.display(),
                            sim.name()
                        ));
                    }
                }
            }
        }
    }
    eprintln!(
        "{classes} classes, {steps} steps run by the machine and {performed} by procedures, \
         back to back with Lean ({procedures} also with Lean's procedures): {} differences",
        differences.len()
    );
    assert!(classes >= 20, "only {classes} classes");
    let mut kinds = std::collections::BTreeMap::new();
    for d in &differences {
        let kind = d.split(':').next().unwrap_or_default().to_string();
        kinds.entry(kind).or_insert((0, d.clone())).0 += 1;
    }
    for (kind, (n, first)) in &kinds {
        eprintln!("{n} differences in {kind}; the first:\n  {first}");
    }
    assert!(differences.is_empty(), "{} differences", differences.len());
}

/// A rule's name as the IR keeps it: `values start within their bounds`
/// is `valuesStartWithinTheirBounds`.
fn camel(name: &str) -> String {
    name.split(' ')
        .enumerate()
        .map(|(i, w)| {
            let mut c = w.chars();
            match (i, c.next()) {
                (0, Some(f)) => f.to_string() + c.as_str(),
                (_, Some(f)) => f.to_uppercase().collect::<String>() + c.as_str(),
                (_, None) => String::new(),
            }
        })
        .collect()
}

/// The rules the port checks are every rule of `Firing` in the contract.
#[test]
fn every_rule_of_the_contract_is_checked() {
    let text = std::fs::read_to_string(format!("{ROOT}/model/self/interpreters.tuml")).unwrap();
    let model = tuml::parse(&text).unwrap();
    let firing = model.classes.iter().find(|c| c.name == "Firing").unwrap();
    let mut written: Vec<&str> = firing.invariants.iter().map(|i| i.name.as_str()).collect();
    let checked: Vec<String> = port::PRECONDITIONS
        .iter()
        .chain(port::POSTCONDITIONS)
        .map(|(n, _)| camel(n))
        .collect();
    let mut checked: Vec<&str> = checked.iter().map(String::as_str).collect();
    written.sort_unstable();
    checked.sort_unstable();
    assert_eq!(written, checked);
}

/// A call that breaks the contract is caught, by the rule it breaks.
#[test]
fn a_call_that_breaks_the_contract_is_caught() {
    let text = std::fs::read_to_string(format!("{ROOT}/model/domain/pump.tuml")).unwrap();
    let model = qed_model::lowering::lower(&tuml::parse(&text).unwrap());
    let sims = Sim::classes(&model).unwrap();
    let sim = &sims[0];
    let (_, obj) = sim.init();
    let step = suite(sim, LIMITS).tests[0][0].clone();
    let given = sim.fire(&obj, &step);
    let good = sim.firing(&obj, &step, None, &given);
    assert_eq!(port::broken(&good), Ok(()));
    let mut wrong = good.clone();
    wrong.finish.state = "Nowhere".into();
    assert!(
        port::broken(&wrong)
            .unwrap_err()
            .contains(&"a firing ends in a state of its machine")
    );
    let mut refused = good.clone();
    refused.outcome = qed_model::interpreters::Outcome::NotAllowed;
    refused.transition = Some(sim.transitions()[0].clone());
    assert!(
        port::broken(&refused)
            .unwrap_err()
            .contains(&"an event out of range or not allowed takes no transition")
    );
    // A caller that breaks a precondition is promised nothing.
    let mut unmet = wrong;
    unmet.start.state = "Nowhere".into();
    assert_eq!(port::broken(&unmet), Ok(()));
    assert_eq!(
        port::unmet(&unmet),
        vec!["a firing starts in a state of its machine"]
    );
}
