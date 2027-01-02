//! `qed ask-for` and `qed read-answer` (step 55) as a person runs them.

use std::process::Command;

const MODEL: &str = "Model Box, version 1.\n\nA Box has:\n  - width: measure in metres with 1 decimals from 0 to 9\n    > Outside.\n\nRule \"narrow\" for a Box:\n  the width is at most 5.\n";

fn qed(args: &[&str]) -> Option<(Option<i32>, String)> {
    let gate = std::env::var("QED_CHECK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../lean/.lake/build/bin/qed-check"
        )
        .into()
    });
    if !std::path::Path::new(&gate).exists() {
        eprintln!("skipped: the Lean gate is not built");
        return None;
    }
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .env("QED_CHECK", gate)
        .output()
        .unwrap();
    let said = String::from_utf8(out.stdout).unwrap() + &String::from_utf8_lossy(&out.stderr);
    Some((out.status.code(), said))
}

#[test]
fn a_question_is_asked_and_its_answer_read() {
    let dir = std::env::temp_dir().join(format!("qed-inquire-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = |n: &str| dir.join(n).to_str().unwrap().to_string();
    let (model, facts) = (path("box.tuml"), path("facts.json"));
    std::fs::write(&model, MODEL).unwrap();
    let given = |v: &str| {
        let text = format!(r#"[{{"class": "Box", "name": "b", "values": {{{v}}}}}]"#);
        std::fs::write(&facts, text).unwrap();
    };
    given("");
    let Some((code, said)) = qed(&["ask-for", &model, &facts]) else {
        return;
    };
    assert_eq!(
        (code, said.as_str()),
        (
            Some(0),
            "1. What is the width of Box b, in metres, from 0 to 9?\n   Outside.\n   It decides the rule \"narrow\" of Box b.\n"
        )
    );
    let answer = |text: &str| qed(&["read-answer", &model, "Box.width", text]).unwrap();
    let (code, said) = answer("about 5");
    let fact = r#"{"value":5,"within":1,"source":"said as about"}"#;
    assert_eq!(code, Some(0));
    assert_eq!(said, format!("from 4 to 6 metres\n{fact}\n"));
    // Too wide to decide: asked again, and closer.
    given(&format!(r#""width": {fact}"#));
    let (_, said) = qed(&["ask-for", &model, &facts]).unwrap();
    assert!(
        said.contains("closer than give or take 1, said as about?"),
        "{said}"
    );
    given(r#""width": 4"#);
    let (_, said) = qed(&["ask-for", &model, &facts, "--closed"]).unwrap();
    assert_eq!(said, "no rule waits for a value\n");
    given(r#""width": 40"#);
    let (code, said) = qed(&["ask-for", &model, &facts]).unwrap();
    assert!(
        code == Some(1) && said.contains("b.width: error[I.Range]"),
        "{said}"
    );

    let (code, said) = answer("wide");
    assert!(
        code == Some(1) && said.contains("it cannot be read: write a number"),
        "{said}"
    );
    let args = ["read-answer", &model, "Box.width", "1", "--format", "json"];
    let json: serde_json::Value = serde_json::from_str(&qed(&args).unwrap().1).unwrap();
    assert_eq!(
        (&json["fact"], &json["refusal"]),
        (&"1".into(), &serde_json::Value::Null)
    );
    assert!(
        qed(&["read-answer", &model, "width", "1"])
            .unwrap()
            .1
            .contains("CLASS.VALUE")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
