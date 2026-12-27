//! `qed mcp` driven as a coding agent drives it, in a scratch project: read
//! the model, try a patch the gate refuses, then apply one it accepts.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const LAMP: &str = "Model Lamp, version 1.

A Lamp has:
  - level: integer from 0 to 9, initially 0
    > How bright the lamp is.

State machine Life for a Lamp:
  - states: Off (initial), Lit
  - on press, Off becomes Lit
";

fn gate() -> Option<String> {
    let g = std::env::var("QED_CHECK").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../lean/.lake/build/bin/qed-check"
        )
        .to_string()
    });
    std::path::Path::new(&g).exists().then_some(g)
}

#[test]
fn an_agent_session() {
    let Some(gate) = gate() else {
        eprintln!("skipped: the Lean gate is not built");
        return;
    };
    let dir = std::env::temp_dir().join(format!("qed-mcp-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("lamp.tuml"), LAMP).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_qed"))
        .arg("mcp")
        .current_dir(&dir)
        .env("QED_CHECK", &gate)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut id = 0;
    let mut request = |method: &str, params: Value| -> Value {
        id += 1;
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        )
        .unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["id"], id);
        v["result"].clone()
    };
    let call = |request: &mut dyn FnMut(&str, Value) -> Value,
                name: &str,
                args: Value|
     -> (String, bool) {
        let r = request("tools/call", json!({"name": name, "arguments": args}));
        (
            r["content"][0]["text"].as_str().unwrap().to_string(),
            r["isError"].as_bool().unwrap(),
        )
    };

    let init = request(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
    );
    assert_eq!(init["protocolVersion"], "2025-06-18");
    assert!(
        init["instructions"]
            .as_str()
            .unwrap()
            .contains("Change a model only through a patch")
    );
    let tools = request("tools/list", json!({}));
    let names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "context",
            "grammar",
            "check",
            "apply",
            "review",
            "render",
            "generate",
            "lift",
            "conform",
            "complete",
            "ask",
            "apply_all",
            "may",
            "plan"
        ]
    );

    let (text, err) = call(
        &mut request,
        "context",
        json!({"model": "lamp.tuml", "detail": "structure"}),
    );
    assert!(
        !err && text.contains("A Lamp has:") && !text.contains("How bright"),
        "{text}"
    );
    let (text, err) = call(
        &mut request,
        "grammar",
        json!({"kind": "patch", "model": "lamp.tuml"}),
    );
    assert!(!err && text.contains("patch ="), "{text}");

    // One report with what a profile refuses: no profile file in the
    // scratch project, so the tool says so.
    let (text, _) = call(
        &mut request,
        "check",
        json!({"model": "lamp.tuml", "profiles": ["no such"]}),
    );
    assert!(text.contains("not a profile name"), "{text}");

    // Paths stay inside the project, profile files too.
    let (text, err) = call(&mut request, "check", json!({"model": "../lamp.tuml"}));
    assert!(err && text.contains("stay inside"), "{text}");
    let (text, err) = call(
        &mut request,
        "check",
        json!({"model": "lamp.tuml", "profile_files": ["../store.toml"]}),
    );
    assert!(err && text.contains("stay inside"), "{text}");
    // A profile file kept anywhere in the project: what it refuses.
    std::fs::write(
        dir.join("store.toml"),
        "name = \"store\"\ncartridges = [\"python-firestore\"]\n\n[firestore]\n",
    )
    .unwrap();
    let (text, _) = call(
        &mut request,
        "check",
        json!({"model": "lamp.tuml", "profile_files": ["store.toml"]}),
    );
    assert!(text.contains("Gen.python-firestore"), "{text}");

    // A patch the gate refuses: every problem comes back, the model is unchanged.
    let bad = "Patch for Lamp, version 1.\n\nAdd:\n  State machine Life for a Lamp:\n    - on boost, Lit becomes Lit, then set the level to the level plus 5\n";
    let (text, err) = call(
        &mut request,
        "apply",
        json!({"model": "lamp.tuml", "patch": bad}),
    );
    assert!(!err && text.contains("R.EffectRange"), "{text}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lamp.tuml")).unwrap(),
        LAMP
    );

    // The review of a good patch, then the patch itself.
    let good = "Patch for Lamp, version 1.\n\nAdd:\n  State machine Life for a Lamp:\n    - on boost, Lit becomes Lit if the level is at most 4, then set the level to the level plus 5\n";
    let (text, err) = call(
        &mut request,
        "review",
        json!({"model": "lamp.tuml", "patch": good}),
    );
    assert!(
        !err && text.contains("boost") && text.contains("mermaid"),
        "{text}"
    );
    let (text, err) = call(
        &mut request,
        "apply",
        json!({"model": "lamp.tuml", "patch": good}),
    );
    assert!(!err, "{text}");
    assert!(
        std::fs::read_to_string(dir.join("lamp.tuml"))
            .unwrap()
            .contains("on boost")
    );

    // Misspelled names with one plausible correction are corrected, and the
    // correction is reported with the result.
    let typo = "Patch for Lamp, version 1.\n\nAdd:\n  State machine Life for a Lamp:\n    - on dim, Litt becomes Lit if the levl is at least 1, then set the level to the level minus 1\n";
    let (text, err) = call(
        &mut request,
        "apply",
        json!({"model": "lamp.tuml", "patch": typo}),
    );
    assert!(
        !err && text.contains("change \"Litt\" to \"Lit\"") && text.contains("\"levl\""),
        "{text}"
    );
    assert!(
        std::fs::read_to_string(dir.join("lamp.tuml"))
            .unwrap()
            .contains("on dim, Lit becomes Lit if the level is at least 1")
    );

    // Someone else changes the model after the agent has read it: the agent
    // says nothing of what it had read, and nothing is lost (step 61a).
    call(&mut request, "context", json!({"model": "lamp.tuml"}));
    let theirs = std::fs::read_to_string(dir.join("lamp.tuml"))
        .unwrap()
        .replace("integer from 0 to 9,", "integer from 0 to 20,");
    std::fs::write(dir.join("lamp.tuml"), &theirs).unwrap();
    let lost = "Patch for Lamp, version 1.\n\nReplace:\n  A Lamp has:\n    - level: integer from 0 to 30, initially 0\n";
    let args = json!({"model": "lamp.tuml", "patch": lost});
    let (text, err) = call(&mut request, "apply", args.clone());
    assert!(!err && text.contains("M.Property"), "{text}");
    assert!(text.contains("from 0 to 20"), "their side is shown: {text}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lamp.tuml")).unwrap(),
        theirs
    );
    // Read again, the patch is on the model of now.
    call(&mut request, "context", json!({"model": "lamp.tuml"}));
    let (text, err) = call(&mut request, "apply", args);
    assert!(!err && !text.contains("M.Property"), "{text}");

    // Several patches at once: one the gate refuses holds up no other.
    let add =
        |line: &str| format!("Patch for Lamp, version 1.\n\nAdd:\n  A Lamp has:\n    - {line}\n");
    let (text, err) = call(
        &mut request,
        "apply_all",
        json!({"model": "lamp.tuml", "patches": [
            add("weight: integer from 0 to 900, initially 1"),
            add("warmth: integer from 1 to 9, initially 0"),
        ]}),
    );
    assert!(!err && text.contains("patch 1: applied"), "{text}");
    assert!(
        text.contains("patch 2: not applied") && text.contains("R.InitialRange"),
        "{text}"
    );
    let now = std::fs::read_to_string(dir.join("lamp.tuml")).unwrap();
    assert!(now.contains("weight") && !now.contains("warmth"), "{now}");

    let (text, err) = call(
        &mut request,
        "complete",
        json!({"text": "Model Lamp, version 1.\n\nA Lamp has:\n  - level: ", "line": 4, "column": 12}),
    );
    assert!(!err && text.contains("\"integer\""), "{text}");

    drop(stdin);
    assert!(child.wait().unwrap().success());
    let _ = std::fs::remove_dir_all(&dir);
}
