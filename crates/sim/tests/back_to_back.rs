//! Back-to-back conformance: tests derived from the model run on the
//! interpreter and on the generated embedded C, and every step agrees:
//! the outcome, the state and every value.
//!
//! A mutation self-test then checks that the suite tells a wrong
//! implementation apart: every condition weakened or strengthened, and every
//! bound moved by one and rule left out, of the deliberate faults (`qed_sim::faults`). Each
//! must fail some test, or be proved to change nothing
//! (`qed_sim::equivalence`, with z3), all but five at most in each model. `qed-bench proofs` does the same for
//! every kind of fault, and for the proofs of the C.
//!
//! Needs gcc; skipped without it.

use std::path::PathBuf;
use std::process::Command;

use qed_cartridge_api::{Emitter, Input, procedure, rewrite, targets};
use qed_model::tuml;
use qed_sim::c::{compile, driver, first_difference, rule_cases, tests};
use qed_sim::equivalence::{Verdict, compare};
use qed_sim::faults::{Kind, faults};
use qed_sim::{Limits, Sim, outcome_word};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn have_gcc() -> bool {
    Command::new("gcc").arg("--version").output().is_ok()
}

fn work(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-sim-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn check(name: &str) {
    if !have_gcc() {
        eprintln!("gcc not found: back-to-back test of {name} skipped");
        return;
    }
    let text = std::fs::read_to_string(format!("{ROOT}/model/domain/{name}.tuml")).unwrap();
    let model = tuml::parse(&text).unwrap();
    let mut out = Emitter::default();
    qed_cartridge_api::Cartridge::generate(
        &qed_cartridge_c_embedded::CEmbedded,
        &Input {
            used: &[],
            model: &model,
            profile: "embedded",
            platform: None,
            cartridges: &["c-embedded".to_string()],
            settings: None,
        },
        &mut out,
    )
    .unwrap();
    let dir = work(name);
    for (p, t) in out.files() {
        std::fs::write(dir.join(p), t).unwrap();
    }
    let sims = Sim::classes(&model).unwrap();
    let sim = &sims[0];
    let c = std::fs::read_to_string(dir.join(format!("{name}.c"))).unwrap();
    let header = std::fs::read_to_string(dir.join(format!("{name}.h"))).unwrap();
    let drv = driver(sim, name, &header).unwrap();
    let derived = tests(sim, Limits::default());
    let mut cases = derived.cases;
    cases.extend(rule_cases(sim, Limits::default()));
    let steps: usize = cases.iter().map(|(_, e)| e.len()).sum();
    eprintln!(
        "{name}: {} tests, {steps} steps, {}/{} transitions fired",
        cases.len(),
        derived.fired,
        derived.transitions
    );
    assert_eq!(
        derived.fired, derived.transitions,
        "{name}: a transition is never fired"
    );
    let exe = compile(&dir, &dir, name, &c, &drv).unwrap();
    let difference = first_difference(&exe, &cases).unwrap();
    assert!(
        difference.is_none(),
        "{name}: the C differs: {difference:?}"
    );

    let mutants_dir = work(&format!("{name}-mutants"));
    let target = targets::c();
    let original = procedure::transformed(&model, target).unwrap();
    let mut mutants = 0;
    let mut survived = Vec::new();
    for fault in faults(&model, &original) {
        let kinds = [
            Kind::ConditionWeakened,
            Kind::ConditionStrengthened,
            Kind::BoundMoved,
            Kind::RuleDropped,
        ];
        if !kinds.contains(&fault.kind) {
            continue;
        }
        let p = rewrite::procedures(&model, target, fault.procedures.clone()).unwrap();
        let mutant = qed_cartridge_c_embedded::file(&model, &p, Some("source")).unwrap();
        let mutant = qed_cartridge_c_embedded::print(&mutant).unwrap();
        mutants += 1;
        let exe = compile(&mutants_dir, &dir, name, &mutant, &drv).unwrap();
        if first_difference(&exe, &cases).unwrap().is_none() {
            survived.push(fault);
        }
    }
    eprintln!(
        "{name}: {}/{mutants} faults of conditions and bounds found",
        mutants - survived.len()
    );
    // What the tests do not find changes nothing, but for a few faults that
    // show only on objects the tests do not reach, which the proof of the C
    // finds (docs/benchmarks/proofs.md).
    let mut missed = 0;
    for f in survived {
        let c = compare(&model, &original, &f.procedures).unwrap();
        let changes = [&c.events, &c.rules, &c.queries].contains(&&Verdict::Differs);
        eprintln!(
            "not found: {}: {}, changes something: {changes}",
            f.element, f.what
        );
        assert!(!changes || f.kind != Kind::RuleDropped, "{}", f.element);
        missed += usize::from(changes);
    }
    assert!(missed <= 5, "{name}: {missed} faults are missed");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&mutants_dir);
}

#[test]
fn pump_conforms() {
    check("pump");
}

#[test]
fn sampler_conforms() {
    check("sampler");
}

#[test]
fn probe_conforms() {
    check("probe");
}

/// Attributes and state machines named with words of C (`register`, `signed`),
/// a state named as in another class: the driver finds the generated names.
#[test]
fn reserved_names_and_two_classes_conform() {
    if !have_gcc() {
        return;
    }
    let file = format!("{ROOT}/model/fixtures/governor.tuml");
    let model = tuml::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
    let target = targets::c();
    let p = procedure::transformed(&model, target).unwrap();
    let p = rewrite::procedures(&model, target, p).unwrap();
    let dir = work("governor");
    for (part, name) in [(None, "governor.h"), (Some("source"), "governor.c")] {
        let made = qed_cartridge_c_embedded::file(&model, &p, part).unwrap();
        let text = qed_cartridge_c_embedded::print(&made).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
    }
    let sims = Sim::classes(&model).unwrap();
    assert_eq!(sims.len(), 2);
    for sim in &sims {
        let r = qed_sim::c::conform(sim, &dir, "governor", Limits::default()).unwrap();
        assert_eq!(r.difference, None, "{}", sim.name());
        assert_eq!(r.fired, r.transitions, "{}", sim.name());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn outcome_words_are_distinct() {
    use qed_cartridge_api::targets::Outcome::*;
    let words: std::collections::BTreeSet<_> = [
        Ok,
        InvalidArgument,
        OutOfRange,
        NotAllowed,
        Refused,
        RuleBroken,
    ]
    .into_iter()
    .map(outcome_word)
    .collect();
    assert_eq!(words.len(), 6);
}
