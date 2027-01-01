//! `qed conform` runs the scenarios of a model (step 65h) on the code made
//! from it: each by its name and the requirements it checks, and the one that
//! an edit of the C breaks. Needs the Lean gate, gcc and rustc; skipped
//! without them.

use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Its events have the names of the driver's own commands, `start` and `holds`.
const MODEL: &str = r#"Model Cooler, version 1.

A Level is one of: Low, High.

A Fan has:
  - speed: integer from 0 to 9, initially 0
  - level: Level, initially Low
  - samples: list of at most 3 integer from 0 to 50

State machine Life for a Fan:
  - states: Off (initial), On
  - inside On: Slow (initial), Fast
  - on start with step (integer from 1 to 5), Off becomes On, then set the speed to the step
  - on push with much (Level), Slow becomes Fast if the speed is at least 3, then set the level to the much
  - after 30 seconds, On becomes Off
  - on holds, On becomes On

Requirement "R-1 rest".
> A fan nobody touches stops.

Scenario "it goes off by itself" for a Fan, checking "R-1 rest":
  - on start with 2 as the step, then it is On and the speed is equal to 2
  - after 30 seconds, then it is Off

Scenario "a fast fan is not pushed twice" for a Fan:
  - given the speed is equal to 8
  - on start with 4 as the step, then it is Slow
  - on push with High as the much, then it is Fast and the level is equal to High
  - on push with Low as the much, then it is refused
"#;

fn there(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

fn qed(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(ROOT)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

/// The model and what is generated from it, in a directory of the test.
fn generated(name: &str) -> Option<(PathBuf, String)> {
    let gate = std::env::var_os("QED_CHECK").map_or_else(
        || Path::new(ROOT).join("lean/.lake/build/bin/qed-check"),
        PathBuf::from,
    );
    if !gate.exists() || !there("gcc") || !there("rustc") {
        eprintln!("the gate, gcc or rustc not found: skipped");
        return None;
    }
    let dir = std::env::temp_dir().join(format!("qed-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let model = dir.join("cooler.tuml");
    std::fs::write(&model, MODEL).unwrap();
    let model = model.to_str().unwrap().to_string();
    let out = dir.join("out");
    let (ok, told) = qed(&[
        "gen",
        "embedded",
        "--model",
        &model,
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(ok, "{told}");
    Some((out, model))
}

#[test]
fn scenarios_run_on_the_generated_c_and_an_edit_breaks_one() {
    let Some((out, model)) = generated("scenarios-c") else {
        return;
    };
    let dir = out.to_str().unwrap();
    let (ok, told) = qed(&["conform", dir, "--model", &model]);
    assert!(ok, "{told}");
    for line in [
        "Fan: scenario \"it goes off by itself\", checking \"R-1 rest\": comes true on the C (2 steps)\n",
        "Fan: scenario \"a fast fan is not pushed twice\": comes true on the C (3 steps)\n",
        "requirement \"R-1 rest\": 1 of its scenarios came true\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }

    let file = out.join("c-embedded/cooler.c");
    let c = std::fs::read_to_string(&file).unwrap();
    let edited = c.replace("30000", "30001");
    assert_ne!(c, edited, "{c}");
    std::fs::write(&file, edited).unwrap();
    let (ok, told) = qed(&["conform", dir, "--model", &model]);
    assert!(!ok, "{told}");
    for line in [
        "\"it goes off by itself\", checking \"R-1 rest\": does not come true on the C, which differs after:\n  init\n  start 2\n  time_passes 30000\n",
        "\"a fast fan is not pushed twice\": comes true on the C (3 steps)\n",
        "requirement \"R-1 rest\": 1 did not, or was not run\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    let _ = std::fs::remove_dir_all(out.parent().unwrap());
}

/// The fields of the generated Rust are private: a scenario that starts from
/// given values is said not to have run, never passed over.
#[test]
fn a_scenario_that_cannot_run_is_told() {
    let Some((out, model)) = generated("scenarios-rust") else {
        return;
    };
    let text = std::fs::read_to_string(&model).unwrap();
    // Lists are not driven on Rust yet.
    let text = text.replace("  - samples: list of at most 3 integer from 0 to 50\n", "");
    std::fs::write(&model, text).unwrap();
    let to = out.to_str().unwrap();
    let (ok, told) = qed(&["gen", "embedded", "--model", &model, "--out", to]);
    assert!(ok, "{told}");
    let dir = out.join("rust-no-std");
    let (ok, told) = qed(&["conform", dir.to_str().unwrap(), "--model", &model]);
    assert!(ok, "{told}");
    for line in [
        "\"it goes off by itself\", checking \"R-1 rest\": comes true on the Rust (2 steps)\n",
        "\"a fast fan is not pushed twice\": not run: it starts from given values, and the fields of the generated Rust are private\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    let _ = std::fs::remove_dir_all(out.parent().unwrap());
}
