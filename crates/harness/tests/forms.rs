//! The commands that write a model in another form: `qed fmt`, `qed ir` and
//! the OCL of its rules. What each writes reads back as the same model.

use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Whether it passed, its standard output, and its standard error.
fn qed(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(ROOT)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-forms-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_model_is_laid_out_and_a_check_writes_nothing() {
    let file = scratch("fmt").join("lamp.tuml");
    let name = file.to_str().unwrap();
    let right = "Model Lamp, version 1.\n\nA Lamp has:\n  - level: integer from 0 to 9\n";
    let wrong = right.replace("\n\nA Lamp", "\n\n\n\nA Lamp");
    std::fs::write(&file, &wrong).unwrap();
    let (passed, _, err) = qed(&["fmt", "--check", name]);
    assert!(
        !passed && err.contains("not formatted (run qed fmt)") && err.contains(name),
        "{err}"
    );
    assert_eq!(read(&file), wrong);
    assert!(qed(&["fmt", name]).0);
    assert_eq!(read(&file), right);
    assert!(qed(&["fmt", "--check", name]).0);
    let (passed, _, err) = qed(&["fmt", "--check", "--canonical", name]);
    assert!(passed, "{err}");
}

/// The canonical JSON, and the compact one that the Lean gate is compared
/// with: of every kind of file that the two share.
#[test]
fn a_model_as_json_is_canonical() {
    let dir = scratch("ir");
    let canonical = read(&Path::new(ROOT).join("model/fixtures/shop.ir.json"));
    let value: serde_json::Value = serde_json::from_str(&canonical).unwrap();
    let file = dir.join("shop.ir.json");
    let name = file.to_str().unwrap();
    std::fs::write(&file, value.to_string()).unwrap();
    let (passed, _, err) = qed(&["ir", "check-fmt", "model/fixtures/shop.ir.json", name]);
    assert!(!passed, "{err}");
    assert!(
        err.contains(&format!("not canonical: {name}")),
        "only the one that is not: {err}"
    );
    let (passed, out, err) = qed(&["ir", "compact", name]);
    assert!(passed, "{err}");
    let compact: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(compact == value && out.lines().count() == 1);
    assert!(qed(&["ir", "fmt", name]).0);
    assert_eq!(read(&file), canonical);
    assert!(qed(&["ir", "check-fmt", name]).0);
    // Derived values, nested attributes and units written out in full: the
    // expansion of an expansion is itself.
    let (passed, once, err) = qed(&["ir", "expand", name]);
    assert!(passed, "{err}");
    std::fs::write(&file, &once).unwrap();
    assert_eq!(qed(&["ir", "expand", name]).1, once);
    // What is no model is refused, with the file untouched.
    std::fs::write(&file, "{\"classes\": 1}").unwrap();
    assert!(!qed(&["ir", "fmt", name]).0);
    assert_eq!(read(&file), "{\"classes\": 1}");
}

/// The rules as OCL: read back they change nothing, and a rule changed in
/// the OCL is a patch that `qed apply` takes.
#[test]
fn rules_go_to_ocl_and_come_back() {
    let dir = scratch("ocl");
    let (model, ocl, patch) = (
        dir.join("tank.tuml"),
        dir.join("tank.ocl"),
        dir.join("edit.tpatch"),
    );
    std::fs::write(
        &model,
        "Model Tank, version 1.

A Tank has:
  - level: integer from 0 to 100

Rule \"not too full\" for a Tank:
  the level is at most 90.
",
    )
    .unwrap();
    let (m, o, p) = (
        model.to_str().unwrap(),
        ocl.to_str().unwrap(),
        patch.to_str().unwrap(),
    );
    let (passed, out, err) = qed(&["export", "--ocl", m]);
    assert!(passed && out.contains("90"), "{out}{err}");
    std::fs::write(&ocl, &out).unwrap();
    let args = ["import", "--ocl", o, "--model", m, "--out", p];
    let (passed, _, err) = qed(&args);
    assert!(passed && err.contains("no patch"), "{err}");
    assert!(!patch.exists());
    std::fs::write(&ocl, out.replace("90", "80")).unwrap();
    let (passed, said, err) = qed(&args[..5]);
    assert!(passed && said.contains("at most 80"), "{said}{err}");
    let (passed, _, err) = qed(&args);
    assert!(passed && err.contains("apply it with qed apply"), "{err}");
    assert_eq!(read(&patch), said);
    let (passed, out, _) = qed(&["patch", p]);
    assert!(passed && out.contains("not too full"), "{out}");
}
