//! An answer that says no (step 63b), given to `qed change` and `qed apply`:
//! its own outcome and exit status, the model unchanged. Needs the Lean
//! gate for a refused patch before it; skipped without it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const LAMP: &str =
    "Model Lamp, version 1.\n\nA Lamp has:\n  - level: integer from 0 to 9, initially 0\n";
const NO: &str = "This cannot be done to Lamp, because:\n> A lamp has no colour, and \"warm\" is not said to be one.\n";

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-refusals-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("lamp.tuml"), LAMP).unwrap();
    dir
}

fn qed(dir: &Path, args: &[&str]) -> Output {
    let gate = std::env::var("QED_CHECK")
        .unwrap_or_else(|_| format!("{ROOT}/lean/.lake/build/bin/qed-check"));
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(dir)
        .env("QED_CHECK", gate)
        .output();
    out.unwrap()
}

/// `qed change` with an answer from a command, and what it gives: its exit
/// status, its output and the transcript.
fn change(name: &str, answer: &str) -> (Option<i32>, String, serde_json::Value) {
    let dir = project(name);
    std::fs::write(dir.join("answer.txt"), answer).unwrap();
    let out = qed(
        &dir,
        &[
            "change",
            "lamp.tuml",
            "--request",
            "make it warm",
            "--command",
            "cat answer.txt",
            "--rounds",
            "1",
            "--transcript",
            "t.json",
        ],
    );
    let model = std::fs::read_to_string(dir.join("lamp.tuml")).unwrap();
    assert_eq!(model, LAMP, "the model is unchanged");
    let t = std::fs::read_to_string(dir.join("t.json")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        serde_json::from_str(&t).unwrap(),
    )
}

#[test]
fn the_change_loop_ends_with_the_reason() {
    let (status, printed, t) = change(
        "loop",
        &format!("Is warm a colour?\n\nAnswer to qed:\n{NO}"),
    );
    assert_eq!(status, Some(3));
    assert_eq!(printed, NO);
    assert_eq!(t["accepted"], false);
    assert_eq!(t["refusal"]["elements"], serde_json::json!(["Lamp"]));
    assert_eq!(
        t["refusal"]["reason"],
        "A lamp has no colour, and \"warm\" is not said to be one."
    );
    assert_eq!(t["rounds"][0]["outcome"], "refused");
    assert_eq!(t["rounds"][0]["patch"], NO);
}

/// A refusal that says nothing, or names what is not there, goes back.
#[test]
fn a_refusal_that_is_none_is_invalid() {
    for (name, answer, told) in [
        (
            "empty",
            "This cannot be done, because:\n>\n".to_string(),
            "a description needs text",
        ),
        (
            "unknown",
            NO.replace("to Lamp", "to Colour"),
            "Lamp has no Colour",
        ),
        (
            "both",
            format!("{NO}\nPatch for Lamp, version 1.\n\nRemove Lamp.\n"),
            "a second answer",
        ),
    ] {
        let (status, printed, t) = change(name, &answer);
        assert_eq!((status, printed.as_str()), (Some(1), ""), "{name}");
        assert_eq!(t["rounds"][0]["outcome"], "invalid", "{name}");
        assert!(t.get("refusal").is_none(), "{name}");
        let feedback = t["rounds"][0]["feedback"].as_str().unwrap();
        assert!(feedback.contains(told), "{name}: {feedback}");
    }
}

#[test]
fn apply_says_what_it_is_given() {
    let dir = project("apply");
    std::fs::write(dir.join("no.tpatch"), NO).unwrap();
    let out = qed(&dir, &["apply", "lamp.tuml", "no.tpatch", "--json"]);
    assert_eq!(out.status.code(), Some(3));
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (&j["applied"], &j["passes"]),
        (&false.into(), &false.into())
    );
    assert_eq!(j["refusal"]["elements"][0], "Lamp");
    let message = j["problems"][0]["message"].as_str().unwrap();
    assert!(message.contains("an answer that says no"), "{message}");
    // The same as text, and among several patches.
    let out = qed(&dir, &["apply", "lamp.tuml", "no.tpatch"]);
    assert_eq!(out.status.code(), Some(3));
    let said = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(said.contains("A lamp has no colour"), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lamp.tuml")).unwrap(),
        LAMP
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn free_text_is_offered_for_patches_only() {
    let dir = project("grammar");
    let g = |args: &[&str]| qed(&dir, &[&["grammar"], args].concat());
    let gbnf = g(&["patch", "--format", "gbnf", "--free-text"]);
    let gbnf = String::from_utf8(gbnf.stdout).unwrap();
    assert!(gbnf.contains("root ::= ( free-line \"\\n\" )* delimiter \"\\n\" final-answer\n"));
    let lark = g(&["patch", "--free-text", "--format", "lark"]);
    let lark = String::from_utf8(lark.stdout).unwrap();
    assert!(lark.contains("start: FREE_TEXT final_answer\n"));
    for wrong in [
        &["model", "--format", "gbnf", "--free-text"][..],
        &["patch", "--free-text"],
    ] {
        assert_eq!(g(wrong).status.code(), Some(1), "{wrong:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_refusal_as_json_is_the_same_answer() {
    let json = serde_json::json!({"refusal": {
        "elements": ["Lamp"],
        "reason": "A lamp has no colour, and \"warm\" is not said to be one."
    }, "patch": null});
    for answer in [
        json.to_string(),
        format!("Is warm a colour?\n\n```json\n{json:#}\n```\n"),
        format!("Answer to qed:\n{json}\n"),
    ] {
        let (status, printed, t) = change("json", &answer);
        assert_eq!((status, printed.as_str()), (Some(3), NO), "{answer}");
        assert_eq!(t["rounds"][0]["outcome"], "refused");
        assert_eq!(t["rounds"][0]["patch"], NO);
    }
    // One that gives no reason, or names what is not there, is no answer.
    for wrong in [
        r#""elements": [], "reason": " ""#,
        r#""elements": ["Moon"], "reason": "No.""#,
    ] {
        let answer = format!("{{\"refusal\": {{{wrong}}}, \"patch\": null}}");
        let (status, printed, t) = change("json-wrong", &answer);
        assert_eq!((status, printed.as_str()), (Some(1), ""), "{answer}");
        assert_eq!(t["rounds"][0]["outcome"], "invalid");
    }
}
