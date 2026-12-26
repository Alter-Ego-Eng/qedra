//! `qed ask` as it is run: text, the JSON contract, refusals, the forms and
//! the tool of `qed mcp`. What is answered is tested in `crates/ask`.

use std::io::Write;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const PUMP: &str = "model/domain/pump.tuml";

fn qed(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(ROOT)
        .output()
        .unwrap()
}

fn said(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

#[test]
fn an_answer_as_text_and_as_json() {
    let q = "Which rules read the remaining?";
    let text = qed(&["ask", PUMP, q]);
    assert!(text.status.success());
    assert_eq!(
        said(&text),
        "Read as:\n> Which rules read the remaining of a Pump?\nFound 1.\n- line 23:\n  > Rule \"never more than programmed\" for a Pump:\n  >   the delivered plus the remaining is at most 5000.\n"
    );
    let out = qed(&["ask", PUMP, q, "--format", "json"]);
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["format"], "qed.v1");
    assert_eq!(v["command"], "ask");
    assert_eq!(v["passes"], true);
    assert_eq!(v["question"], "Which rules read the remaining of a Pump?");
    assert_eq!(v["answer"]["found"], 1);
    let answer: qed_model::answers::Answer = serde_json::from_value(v["answer"].clone()).unwrap();
    assert_eq!(qed_ask::text(&answer).unwrap(), said(&text));
}

#[test]
fn a_question_that_is_none_is_refused_with_the_nearest_forms() {
    let q = "Which rules hate the rate of a Pump?";
    let text = qed(&["ask", PUMP, q]);
    assert_eq!(text.status.code(), Some(1));
    assert!(
        said(&text).contains("ask, for example:\n  Which rules read the NAME of a CLASS?"),
        "{}",
        said(&text)
    );
    let out = qed(&["ask", PUMP, q, "--format", "json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["passes"], false);
    assert_eq!(v["problems"][0]["rule"], "Read");
    assert_eq!(v["problems"][0]["location"]["file"], "question");
    assert!(v.get("answer").is_none());
}

#[test]
fn the_forms_and_what_may_come_next() {
    assert!(said(&qed(&["ask", PUMP])).contains("Who may ACTION a CLASS?\n"));
    assert_eq!(
        said(&qed(&["ask", PUMP, "Which rules ", "--complete"])),
        "\"does\"\n\"read\"\n"
    );
    assert!(!qed(&["ask", PUMP, "a", "b"]).status.success());
    assert!(!qed(&["ask", PUMP, "--limit", "x"]).status.success());
}

#[test]
fn an_agent_asks() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_qed"))
        .arg("mcp")
        .current_dir(ROOT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for (id, args) in [
        json!({"model": PUMP, "question": "Which transitions set the rate of a Pump?", "limit": 1}),
        json!({"model": PUMP, "question": "--complete"}),
        json!({"model": "../x.tuml", "question": "Which Pump is there?"}),
    ]
    .into_iter()
    .enumerate()
    {
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
                   "params": {"name": "ask", "arguments": args}})
        )
        .unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let results: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["result"].clone())
        .collect();
    let text = results[0]["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Found 4.\n- line 29:") && text.ends_with("And 3 more.\n"),
        "{text}"
    );
    assert_eq!(results[0]["isError"], false);
    assert_eq!(results[1]["isError"], true);
    assert_eq!(results[2]["isError"], true);
}
