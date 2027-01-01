//! `qed fix` and `qed patch`: a misspelled name with one nearest name is
//! corrected in the model or in the patch, what is left is told, a dry run
//! writes nothing; a patch is printed in words and as JSON.

use std::path::PathBuf;
use std::process::Command;

const LAMP: &str = "Model Lamp, version 1.

A Lamp has:
  - brightness: integer from 0 to 9, initially 0

State machine Life for a Lamp:
  - states: Off (initial), Lit
  - on press, Off becomes Lit
";

const PATCH: &str = "Patch for Lamp, version 1.

Remove from a Lamp:
  - brightness
";

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-fixing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whether it passed, its standard output, and its standard error.
fn qed(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn a_misspelled_name_in_a_model_is_corrected() {
    let file = scratch("model").join("lamp.tuml");
    let name = file.to_str().unwrap();
    let read = || std::fs::read_to_string(&file).unwrap();
    let wrong = LAMP.replace("becomes Lit", "becomes Litt");
    std::fs::write(&file, &wrong).unwrap();
    let (passed, out, err) = qed(&["fix", name, "--dry-run"]);
    assert!(passed, "{out}{err}");
    assert_eq!(out, LAMP);
    assert!(err.contains("1 fix") && err.contains("(dry run)"), "{err}");
    assert_eq!(read(), wrong, "a dry run writes nothing");
    let (passed, out, err) = qed(&["fix", name]);
    assert!(passed, "{out}{err}");
    assert!(err.contains("lamp.tuml:8:"), "{err}");
    assert_eq!(read(), LAMP);
    // Nothing to correct: nothing changes.
    let (passed, _, err) = qed(&["fix", name]);
    assert!(passed && err.contains("0 fixes"), "{err}");
    assert_eq!(read(), LAMP);
}

/// What has no single plausible correction is left as written, and told.
#[test]
fn what_cannot_be_corrected_is_told() {
    let file = scratch("left").join("lamp.tuml");
    let name = file.to_str().unwrap();
    let wrong = LAMP.replace("becomes Lit", "becomes Submerged");
    std::fs::write(&file, &wrong).unwrap();
    let (passed, out, _) = qed(&["fix", name]);
    assert!(!passed && out.contains("Submerged"), "{out}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), wrong);
    let (passed, _, err) = qed(&["fix", name, "--all"]);
    assert!(!passed && err.contains("unknown option --all"), "{err}");
}

/// In a patch too; but a name to remove is never guessed, since the wrong
/// element would go.
#[test]
fn a_misspelled_name_in_a_patch_is_corrected() {
    let dir = scratch("patch");
    let (model, patch) = (dir.join("lamp.tuml"), dir.join("dim.tpatch"));
    std::fs::write(&model, LAMP).unwrap();
    let (model, name) = (model.to_str().unwrap(), patch.to_str().unwrap());
    let right = "Patch for Lamp, version 1.

Add:
  Rule \"not too bright\" for a Lamp:
    the brightness is at most 5.
";
    std::fs::write(&patch, right.replace("brightness", "brightnes")).unwrap();
    let (passed, out, err) = qed(&["fix", model, "--patch", name]);
    assert!(passed && err.contains("dim.tpatch:5:"), "{out}{err}");
    assert_eq!(std::fs::read_to_string(&patch).unwrap(), right);

    let wrong = PATCH.replace("brightness", "brightnes");
    std::fs::write(&patch, &wrong).unwrap();
    let (passed, out, _) = qed(&["fix", model, "--patch", name]);
    assert!(
        !passed && out.contains("its attributes are: brightness"),
        "{out}"
    );
    assert_eq!(std::fs::read_to_string(&patch).unwrap(), wrong);
    assert_eq!(std::fs::read_to_string(model).unwrap(), LAMP);
}

#[test]
fn a_patch_is_printed_in_words_and_as_json() {
    let dir = scratch("forms");
    let (words, json) = (dir.join("dim.tpatch"), dir.join("dim.json"));
    std::fs::write(&words, PATCH).unwrap();
    let words = words.to_str().unwrap();
    let (passed, out, err) = qed(&["patch", words]);
    assert!(passed && out == PATCH, "{out}{err}");
    let (passed, out, err) = qed(&["patch", words, "--format", "json"]);
    assert!(passed, "{err}");
    serde_json::from_str::<serde_json::Value>(&out).unwrap();
    std::fs::write(&json, out).unwrap();
    let (passed, out, err) = qed(&["patch", json.to_str().unwrap()]);
    assert!(passed && out == PATCH, "{out}{err}");
    for (more, said) in [
        (&["--format", "xml"][..], "use text or json"),
        (&["--json"], "usage: qed patch"),
    ] {
        let (passed, _, err) = qed(&[&["patch", words], more].concat());
        assert!(!passed && err.contains(said), "{err}");
    }
}
