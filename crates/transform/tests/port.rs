//! The transformation engine as a port (step 56e): every run is checked
//! against the contract of `model/self/interpreters.tuml` (`Run`), whose
//! rules the self cartridge generates; the contract names the oracle that
//! checks what each transformation of the repository gives.

use qed_model::interpreters::{Ending, Run};
use qed_model::tuml;
use qed_transform::port;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn contract() -> qed_model::ir::Model {
    let text = std::fs::read_to_string(format!("{ROOT}/model/self/interpreters.tuml")).unwrap();
    tuml::parse(&text).unwrap()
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

#[test]
fn every_rule_of_the_contract_is_checked() {
    let model = contract();
    let run = model.classes.iter().find(|c| c.name == "Run").unwrap();
    let mut written: Vec<&str> = run.invariants.iter().map(|i| i.name.as_str()).collect();
    let checked: Vec<String> = port::RULES.iter().map(|(n, _)| camel(n)).collect();
    let mut checked: Vec<&str> = checked.iter().map(String::as_str).collect();
    written.sort_unstable();
    checked.sort_unstable();
    assert_eq!(written, checked);
}

/// A transformation added to the repository names the oracle it is kept
/// back to back with, in the contract.
#[test]
fn every_transformation_has_an_oracle_in_the_contract() {
    let model = contract();
    let run = model.classes.iter().find(|c| c.name == "Run").unwrap();
    let said = run
        .description
        .clone()
        .unwrap_or_default()
        .replace('\n', " ");
    let mut files: Vec<String> = std::fs::read_dir(format!("{ROOT}/model/transformations"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tuml"))
        .collect();
    files.sort();
    assert!(files.len() >= 8);
    for f in files {
        assert!(
            said.contains(&format!("`{f}`")),
            "model/transformations/{f}: name its oracle in the description of Run (model/self/interpreters.tuml)"
        );
    }
}

/// A change of a run's record.
type Change = fn(&mut Run);

fn record() -> Run {
    Run {
        transformation: "Measure".into(),
        reads: vec!["Shapes".into()],
        given: vec!["Shapes".into()],
        instances: 1,
        target: "Sizes".into(),
        classes: vec!["Sizes".into(), "Size".into()],
        made: Some("Sizes".into()),
        refusals: Vec::new(),
        ending: Ending::Output,
        depth: 3,
    }
}

#[test]
fn a_run_that_breaks_the_contract_is_caught() {
    assert!(port::broken(&record()).is_empty());
    let cases: [(Change, &str); 5] = [
        (
            |r| r.given = vec!["Other".into()],
            "a run is given the metamodels it reads",
        ),
        (
            |r| r.instances = 2,
            "a run is given one instance of each metamodel",
        ),
        (
            |r| r.made = Some("Shape".into()),
            "an output is an object of the target",
        ),
        (
            |r| r.refusals = vec!["no".into()],
            "an output has no refusals",
        ),
        (|r| r.depth = 257, "a run stays within its depth"),
    ];
    for (change, rule) in cases {
        let mut r = record();
        change(&mut r);
        assert_eq!(port::broken(&r), vec![rule]);
    }
    let mut refused = record();
    refused.ending = Ending::Refusal;
    refused.made = None;
    assert_eq!(port::broken(&refused), vec!["a refusal gives its reasons"]);
    // A run that cannot start is a failure, whatever it was given.
    let mut failed = refused;
    failed.ending = Ending::Failure;
    failed.given = Vec::new();
    assert!(port::broken(&failed).is_empty());
}
