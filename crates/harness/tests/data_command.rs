//! `qed read` and `qed edit`: a data file of a format of one's own, by its grammar and its
//! metamodel, on the example of examples/exchange. The files it records are what the commands
//! give back.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("examples/exchange")
}

/// The Lean gate, which the command looks for from the folder it runs in.
fn gate() -> PathBuf {
    root().join("../../lean/.lake/build/bin/qed-check")
}

fn qed(args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_qed"));
    cmd.current_dir(root())
        .env("QED_CHECK", gate())
        .args(args)
        .args([
            "--grammar",
            "grammars/catalogue.print.ebnf",
            "--metamodel",
            "metamodels/catalogue.tuml",
        ]);
    cmd.output().unwrap()
}

fn said(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-data-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn recorded(name: &str) -> String {
    std::fs::read_to_string(root().join("data").join(name)).unwrap()
}

#[test]
fn a_file_is_read_as_the_json_that_is_recorded() {
    let text = said(&qed(&["read", "data/stock.cat"]));
    assert_eq!(text, recorded("stock.json"));
}

#[test]
fn a_file_is_read_to_a_file_and_by_record_and_by_position() {
    let dir = folder("read");
    let out = dir.join("stock.json");
    let result = qed(&["read", "data/stock.cat", "--out", out.to_str().unwrap()]);
    assert!(result.status.success());
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        recorded("stock.json")
    );
    // One record, with who refers to it.
    let one = said(&qed(&["read", "data/stock.cat", "--record", "#10"]));
    assert!(one.contains("#10") && one.contains("lid"), "{one}");
    // Where each record stands in the file.
    let at = said(&qed(&["read", "data/stock.cat", "--positions"]));
    assert!(at.contains("#10"), "{at}");
}

#[test]
fn the_edits_that_are_recorded_give_the_file_and_the_report_that_are_recorded() {
    let dir = folder("edit");
    let (out, report) = (dir.join("edited.cat"), dir.join("report.json"));
    let result = qed(&[
        "edit",
        "data/stock.cat",
        "--edits",
        "data/edits.json",
        "--out",
        out.to_str().unwrap(),
        "--report",
        report.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        recorded("edited.cat")
    );
    assert_eq!(
        std::fs::read_to_string(&report).unwrap(),
        recorded("report.json")
    );
    // Without a place for them, the file is on standard output.
    let text = said(&qed(&[
        "edit",
        "data/stock.cat",
        "--edits",
        "data/edits.json",
    ]));
    assert_eq!(text, recorded("edited.cat"));
}

#[test]
fn an_edit_of_nothing_changes_nothing_and_a_record_that_is_referred_to_stays() {
    let dir = folder("none");
    let none = dir.join("none.json");
    std::fs::write(&none, "{}").unwrap();
    let text = said(&qed(&[
        "edit",
        "data/stock.cat",
        "--edits",
        none.to_str().unwrap(),
    ]));
    assert_eq!(
        text,
        std::fs::read_to_string(root().join("data/stock.cat")).unwrap()
    );
    let remove = dir.join("remove.json");
    std::fs::write(&remove, "{\"remove\": [\"#10\"]}").unwrap();
    let out = qed(&[
        "edit",
        "data/stock.cat",
        "--edits",
        remove.to_str().unwrap(),
    ]);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("#10 cannot be removed: it is still referred to by #20, #21, #40")
    );
}

#[test]
fn the_flags_are_checked() {
    let no_format = Command::new(env!("CARGO_BIN_EXE_qed"))
        .current_dir(root())
        .env("QED_CHECK", gate())
        .args(["read", "data/stock.cat"])
        .output()
        .unwrap();
    assert!(!no_format.status.success());
    assert!(String::from_utf8_lossy(&no_format.stderr).contains("name the grammar"));
    let wrong = qed(&["read", "data/stock.cat", "--edits", "x.json"]);
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("unexpected argument"));
    let no_edits = qed(&["edit", "data/stock.cat"]);
    assert!(!no_edits.status.success());
    assert!(String::from_utf8_lossy(&no_edits.stderr).contains("--edits FILE.json"));
    let missing = qed(&["read", "data/nothing.cat"]);
    assert!(!missing.status.success());
    let value = qed(&["read", "data/stock.cat", "--out"]);
    assert!(!value.status.success());
}
