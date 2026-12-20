//! Numbers written with their units (step 49, asked by ink): the unit gate
//! reads them as values of that unit. Needs the Lean gate; skipped without.

use std::path::Path;
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The diagnostics of `qed check` on the classroom with `rule`.
fn check(rule: &str) -> Option<String> {
    let gate = format!("{ROOT}/lean/.lake/build/bin/qed-check");
    if !Path::new(&gate).exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("qed-quantities-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{}.tuml", rule.len()));
    std::fs::write(
        &file,
        format!(
            "Model School, version 1.\n\nA Classroom has:\n  - pupils: integer from 0 to 40\n  - floor: measure in square metres with 2 decimals from 0 to 500\n\nRule \"room\" for a Classroom:\n  {rule}.\n"
        ),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(["check", file.to_str().unwrap()])
        .env("QED_CHECK", &gate)
        .output()
        .unwrap();
    Some(String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr))
}

#[test]
fn a_count_times_a_number_with_its_unit_is_a_measure() {
    let Some(out) = check("the floor is at least the pupils times 1.8 square metres") else {
        return;
    };
    assert!(out.contains("passes the gate"), "{out}");
}

#[test]
fn numbers_in_another_unit_or_finer_are_refused() {
    let Some(out) = check("the floor is at least 90000 square centimetres") else {
        return;
    };
    assert!(
        out.contains("U.Mismatch")
            && out.contains("with square centimetres: the same quantity in two units"),
        "{out}"
    );
    let out = check("the floor is at least the pupils times 1.805 square metres").unwrap();
    assert!(
        out.contains(
            "1.805 square metres has more decimals than the measure it is used with holds"
        ),
        "{out}"
    );
    assert!(!out.contains("E.RuleType"), "{out}");
    let out = check("the floor is at least 9 metres").unwrap();
    assert!(
        out.contains("with metres, which measure different quantities"),
        "{out}"
    );
    // A plain number is still of the unit it is used with, and a count
    // times it is a plain number.
    let out = check("the floor is at least the pupils times 1.8").unwrap();
    assert!(out.contains("with a plain number"), "{out}");
}
