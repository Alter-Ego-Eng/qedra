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
    generated_from(name, "cooler", MODEL)
}

fn generated_from(name: &str, file: &str, text: &str) -> Option<(PathBuf, String)> {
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
    let model = dir.join(format!("{file}.tuml"));
    std::fs::write(&model, text).unwrap();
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

/// A model with operations the C has (one that refuses, one of an enumeration
/// and a truth value), one that no class calls, one somebody else provides,
/// and a kind of text.
const GAUGE: &str = r#"Model Gauge, version 1.

A Zone is one of: Safe, Hot.

A RunId is text written as an uppercase letter then "-" then 2 digits.

Operation halved with level (integer from negative 10 to 10) gives integer from 0 to 10 or refuses:
  - refuses if the level is less than 0
  - the level if the level is less than 6
  - 5 otherwise

Operation zone with raw (integer from 0 to 100) and strict (boolean) gives Zone:
  - Hot if the raw is greater than 50 or the strict is equal to true
  - Safe otherwise

Operation unused with raw (integer from 0 to 100) gives integer from 0 to 100:
  - the raw otherwise

Operation median with values (list of at most 3 integer from 0 to 100) gives integer from 0 to 100 or refuses.

Operation doubled with raw (integer from 0 to 50) gives integer from 0 to 100.

A Gauge has:
  - level: integer from 0 to 10, initially 0
  - zone: Zone, initially Safe
  - middle: integer from 0 to 100, initially 0
  - seen: list of at most 3 integer from 0 to 100

State machine Life for a Gauge:
  - states: On (initial)
  - on halve with by (integer from negative 10 to 10), On becomes On, then set the level to the result of halved with (the by) or refuse
  - on look with raw (integer from 0 to 100), On becomes On, then set the zone to the result of zone with (the raw, false)
  - on filter, On becomes On, then set the middle to the result of median with (the seen) or refuse
  - on double with raw (integer from 0 to 50), On becomes On, then set the middle to the result of doubled with (the raw)

Requirement "R-1 halves".
> A level is halved.

Examples of halved, checking "R-1 halves":
  - with 4 as the level, it gives 4
  - with 9 as the level, it gives 5
  - with negative 1 as the level, it refuses

Examples of zone:
  - with 50 as the raw and false as the strict, it gives Safe
  - with 0 as the raw and true as the strict, it gives Hot

Examples of unused:
  - with 1 as the raw, it gives 1

Examples of median:
  - with 3, 9 and 4 as the values, it gives 4
  - with 3 as the values, it refuses

Examples of doubled:
  - with 21 as the raw, it gives 42

Examples of a RunId:
  - "H-01" is one
"#;

#[test]
fn examples_run_on_the_generated_c_and_an_edit_breaks_one() {
    let Some((out, model)) = generated_from("examples-c", "gauge", GAUGE) else {
        return;
    };
    let dir = out.to_str().unwrap();
    let (ok, told) = qed(&["conform", dir, "--model", &model]);
    assert!(ok, "{told}");
    for line in [
        "\nexamples of halved, checking \"R-1 halves\": come true on the C (3 examples)\n",
        "\nexamples of zone: come true on the C (2 examples)\n",
        "\nexamples of unused: not run: no class calls the operation",
        "\nexamples of median: not run: the integrator provides the operation",
        "\nexamples of RunId: not run: the generated C holds no texts\n",
        "requirement \"R-1 halves\": the examples of halved came true\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }

    // What the integrator provides, on the integrator's own C.
    let library = out.join("library.c");
    let good = "#include \"gauge.h\"\n#define MIDDLE 1\nbool gauge_median(const int32_t values[], uint32_t values_count, int32_t *result)\n{\n    if (values_count < 3U) return false;\n    int32_t a = values[0], b = values[1], c = values[2];\n    *result = a > b ? (b > c ? b : (a > c ? c : a)) : (a > c ? a : (b > c ? c : b));\n    return true;\n}\nint32_t gauge_doubled(int32_t raw) { return raw * 2; }\n";
    std::fs::write(&library, good).unwrap();
    let given = ["--library", library.to_str().unwrap()];
    let with_library = || qed(&[&["conform", dir, "--model", &model][..], &given[..]].concat());
    let (ok, told) = with_library();
    assert!(ok, "{told}");
    for line in [
        "\nexamples of median: come true on the C (2 examples)\n",
        "\nexamples of doubled: come true on the C (1 examples)\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    std::fs::write(&library, good.replace("return false", "values_count = 3U")).unwrap();
    let (ok, told) = with_library();
    assert!(!ok, "{told}");
    let line = "examples of median: do not come true on the C:\n  median [3 9 4]\n  median [3]\n  model: refuses\n";
    let alone = "examples of median: do not come true on the C:\n  median [3]\n  model: refuses\n";
    assert!(told.contains(line) || told.contains(alone), "{told}");

    let file = out.join("c-embedded/gauge.c");
    let c = std::fs::read_to_string(&file).unwrap();
    let edited = c.replace("level < 0", "level < -1");
    assert_ne!(c, edited, "{c}");
    std::fs::write(&file, edited).unwrap();
    let (ok, told) = qed(&["conform", dir, "--model", &model]);
    assert!(!ok, "{told}");
    for line in [
        "examples of halved, checking \"R-1 halves\": do not come true on the C:\n  halved -1\n  model: refuses\n  C:     -1\n",
        "requirement \"R-1 halves\": the examples of halved did not, or were not run\n",
    ] {
        assert!(told.contains(line), "{line}\n{told}");
    }
    let _ = std::fs::remove_dir_all(out.parent().unwrap());
}
