//! Back-to-back conformance: tests derived from the model run on the
//! interpreter and on the generated embedded C, and every step agrees:
//! the outcome, the state and every value.
//!
//! A mutation self-test then checks that the suite tells a wrong
//! implementation apart: every condition comparison of the C is weakened
//! in turn (`<` to `<=`, `>` to `>=`); most mutants must fail some test (a
//! survivor is printed: it is equivalent on every object the tests reach).
//!
//! Needs gcc; skipped without it.

use std::path::PathBuf;
use std::process::Command;

use qed_cartridge_api::{Emitter, Input};
use qed_model::tuml;
use qed_sim::c::{compile, driver, first_difference, tests};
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
    let cases = derived.cases;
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
    let mut killed = 0;
    let mut survived = Vec::new();
    let mut mutants = 0;
    for (k, _) in c.match_indices(" > ").chain(c.match_indices(" < ")) {
        let line_start = c[..k].rfind('\n').map_or(0, |i| i + 1);
        let line = &c[line_start..c[k..].find('\n').map_or(c.len(), |i| k + i)];
        // Conditions of the code only: not the ACSL comments, not loops, not
        // the capacity checks, which the model's conditions make redundant.
        if !line.contains("if (")
            || line.contains('\\')
            || line.contains("position")
            || line.contains("_count < ")
        {
            continue;
        }
        let op = &c[k + 1..k + 2];
        let mutant = format!("{} {op}= {}", &c[..k], &c[k + 3..]);
        mutants += 1;
        let exe = compile(&mutants_dir, &dir, name, &mutant, &drv).unwrap();
        if first_difference(&exe, &cases).unwrap().is_some() {
            killed += 1;
        } else {
            survived.push(line.trim().to_string());
        }
    }
    eprintln!("{name}: {killed}/{mutants} condition mutants killed; equivalent: {survived:?}");
    assert!(killed * 10 >= mutants * 8, "{name}: too few mutants killed");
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
