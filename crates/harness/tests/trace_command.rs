//! `qed trace MODEL ...`: from a line of generated code to the line of the model it comes
//! from, in each of the forms the command has, on the pump and the C that is generated for it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MODEL: &str = "model/domain/pump.tuml";
const C: &str = "generated/embedded/pump/c-embedded/pump.c";
const BRANCH: &str = "Pump.Therapy[Running->Alarmed on occlusion]";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
}

fn qed(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qed"))
        .arg("trace")
        .args(args)
        .current_dir(root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn said(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// The line after the comment that names the branch.
fn line_of_branch() -> usize {
    let text = std::fs::read_to_string(root().join(C)).unwrap();
    text.lines()
        .position(|l| l.contains(&format!("/* {BRANCH}")))
        .unwrap()
        + 2
}

#[test]
fn a_line_of_code_is_traced_to_the_line_of_the_model() {
    let place = format!("{C}:{}", line_of_branch());
    let text = said(&qed(&[MODEL, &place], ""));
    assert!(text.starts_with("model/domain/pump.tuml:"), "{text}");
    assert!(text.contains(BRANCH), "{text}");
    // A line that comes from no element, and a place that is none.
    let none = said(&qed(&[MODEL, &format!("{C}:1")], ""));
    assert!(none.contains("no model element"), "{none}");
    let wrong = qed(&[MODEL, "pump.c"], "");
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("expected FILE:LINE"));
}

#[test]
fn the_coverage_counts_the_lines_that_are_traced() {
    let text = said(&qed(&[MODEL, "--coverage", C], ""));
    assert!(text.contains("code lines traced"), "{text}");
    assert!(text.lines().last().unwrap().starts_with("all: "), "{text}");
}

#[test]
fn the_findings_of_a_tool_are_followed_by_their_model_line() {
    let finding = format!("{C}:{}: warning: something", line_of_branch());
    let text = said(&qed(&[MODEL], &format!("{finding}\nnothing here\n")));
    assert!(text.contains(&finding), "{text}");
    assert!(
        text.contains("  = model: model/domain/pump.tuml:"),
        "{text}"
    );
    assert!(text.contains("nothing here"), "{text}");
}

#[test]
fn a_folder_is_traced_as_canonical_json() {
    let text = said(&qed(
        &[MODEL, "--dir", "generated/embedded/pump/c-embedded"],
        "",
    ));
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(json.is_object(), "{text}");
    assert!(text.contains(BRANCH), "the branch is in the trace");
}

#[test]
fn a_model_that_is_not_there_or_does_not_read_is_refused() {
    let missing = qed(&["model/nothing.tuml"], "");
    assert!(!missing.status.success());
    let dir = std::env::temp_dir().join(format!("qed-trace-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.tuml");
    std::fs::write(&bad, "this is no model\n").unwrap();
    let out = qed(&[bad.to_str().unwrap()], "");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("does not read"));
}
