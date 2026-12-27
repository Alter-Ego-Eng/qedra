//! A patch as JSON (step 63a) wherever qed reads one from an LLM: `qed
//! apply`, `qed change`, the MCP server and the library. Problems point into
//! the JSON. Needs the Lean gate; skipped without it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use qed_core::Workspace;
use qed_core::library::{Library, Operations as _, Settings, Verdict, settings};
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
    let found = Path::new(&g).exists().then_some(g);
    if found.is_none() {
        eprintln!("skipped: the Lean gate is not built");
    }
    found
}

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("qed-patch-json-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("lamp.tuml"), LAMP).unwrap();
    dir
}

fn qed(dir: &Path, gate: &str, args: &[&str]) -> (Output, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(dir)
        .env("QED_CHECK", gate)
        .output()
        .unwrap();
    let said =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    (out, said)
}

fn answer(operations: Value) -> String {
    json!({"refusal": null, "patch": {
        "model": "Lamp", "version": 1, "description": null, "operations": operations}})
    .to_string()
}

/// Two operations, the second with a sentence on its second line.
fn adding(attribute: &str) -> String {
    answer(json!([
        {"Addition": {"declarations": ["A Shade is one of: Clear, Dark."]}},
        {"Addition": {"declarations": [
            "A Room has:\n  - name: text",
            format!("A Lamp has:\n  - {attribute}"),
        ]}},
    ]))
}

#[test]
fn apply_reads_json_and_its_problems_point_into_it() {
    let Some(gate) = gate() else { return };
    let dir = project("apply");
    let run = |answer: &str, more: &[&str]| {
        std::fs::write(dir.join("a.json"), answer).unwrap();
        qed(
            &dir,
            &gate,
            &[&["apply", "lamp.tuml", "a.json"], more].concat(),
        )
    };
    // A name that does not resolve, at its line and column of the string.
    let (out, said) = run(&adding("shade: Shad"), &[]);
    assert!(!out.status.success());
    let place = "a.json#/patch/operations/1/Addition/declarations/1:2:12: error: ";
    assert!(said.contains(place), "{said}");
    let (_, said) = run(&adding("shade: Shad"), &["--format", "json"]);
    let start = said.find('{').unwrap();
    let mut objects = serde_json::Deserializer::from_str(&said[start..]).into_iter::<Value>();
    let object = objects.next().unwrap().unwrap();
    assert_eq!(
        object["problems"][0]["location"],
        json!({"file": "a.json#/patch/operations/1/Addition/declarations/1", "line": 2, "column": 12})
    );
    // What the gate refuses.
    let (out, said) = run(&adding("heat: integer from 9 to 0, initially 0"), &[]);
    assert!(!out.status.success());
    let place = "a.json#/patch/operations/1/Addition/declarations/1:2:";
    assert!(said.contains(place) && said.contains("error[R."), "{said}");
    // JSON that is no patch, and an answer that says why there is none.
    let (_, said) = run("{\"patch\": {\"model\": 3}}", &["--format", "markdown"]);
    assert!(said.contains("the JSON is not a patch: "), "{said}");
    let refusal =
        json!({"refusal": {"elements": ["Lamp"], "reason": "It has no battery."}, "patch": null});
    let (out, said) = run(&refusal.to_string(), &[]);
    assert!(!out.status.success());
    let why = "cannot be done to Lamp, because: It has no battery.";
    assert!(said.contains(why), "{said}");
    assert_eq!(
        std::fs::read_to_string(dir.join("lamp.tuml")).unwrap(),
        LAMP
    );
    // One plausible correction is made, and its place told.
    let (out, said) = run(&adding("shade: Shad, initially Dark"), &["--fix"]);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("line 2: /patch/operations/1/"), "{said}");
    let model = std::fs::read_to_string(dir.join("lamp.tuml")).unwrap();
    assert!(
        model.contains("  - shade: Shade, initially Dark\n"),
        "{model}"
    );
    // The same patch in words, for people.
    let (out, said) = qed(&dir, &gate, &["patch", "a.json"]);
    assert!(out.status.success());
    assert!(said.starts_with("Patch for Lamp, version 1.\n"), "{said}");
    assert!(
        said.contains("\n  A Shade is one of: Clear, Dark.\n"),
        "{said}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_change_loop_reads_json_and_records_the_text() {
    let Some(gate) = gate() else { return };
    let dir = project("change");
    std::fs::write(dir.join("1.json"), adding("shade: Lantern")).unwrap();
    std::fs::write(dir.join("2.json"), adding("shade: Shade, initially Dark")).unwrap();
    std::fs::write(
        dir.join("llm.py"),
        "import json, sys\n\
         r = json.load(sys.stdin)\n\
         s = json.loads(r['schema'])\n\
         assert s['required'] == ['refusal', 'patch']\n\
         assert 'Lamp' in r['schema']\n\
         if r['round'] == 2:\n\
         \x20   assert r['history'][0]['patch'].startswith('{')\n\
         \x20   where = '/patch/operations/1/Addition/declarations/1, line 2, column 12'\n\
         \x20   assert where in r['feedback'], r['feedback']\n\
         print('Here it is:\\n```json\\n' + open(f\"{r['round']}.json\").read() + '\\n```')\n",
    )
    .unwrap();
    let args = [
        "change",
        "lamp.tuml",
        "--request",
        "Shades.",
        "--command",
        "python3 -I llm.py",
        "--transcript",
        "t.json",
    ];
    let (out, said) = qed(&dir, &gate, &args);
    assert!(out.status.success(), "{said}");
    let t: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("t.json")).unwrap()).unwrap();
    assert_eq!(t["rounds"][0]["outcome"], "invalid");
    let recorded = t["rounds"][1]["patch"].as_str().unwrap();
    assert!(
        recorded.starts_with("Patch for Lamp, version 1.\n"),
        "{recorded}"
    );
    // The record replays.
    std::fs::write(dir.join("lamp.tuml"), LAMP).unwrap();
    std::fs::write(dir.join("r.tpatch"), recorded).unwrap();
    let (out, said) = qed(&dir, &gate, &["apply", "lamp.tuml", "r.tpatch"]);
    assert!(out.status.success(), "{said}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_agent_applies_json() {
    let Some(gate) = gate() else { return };
    let dir = project("mcp");
    let mut child = Command::new(env!("CARGO_BIN_EXE_qed"))
        .arg("mcp")
        .current_dir(&dir)
        .env("QED_CHECK", &gate)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let calls = [
        ("context", json!({"model": "lamp.tuml"})),
        (
            "apply",
            json!({"model": "lamp.tuml", "patch": adding("shade: Shade, initially Dark")}),
        ),
        // On the model as the agent has just changed it.
        (
            "apply_all",
            json!({"model": "lamp.tuml", "patches": [
                answer(json!([{"Replacement": {"declarations": ["A Shade is one of: Clear, Dark, Blue."]}}])),
                answer(json!([{"Removal": {"what": null, "name": "Room"}}])),
            ]}),
        ),
    ];
    for (id, (name, arguments)) in calls.iter().enumerate() {
        let params = json!({"name": name, "arguments": arguments});
        let call = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params});
        writeln!(stdin, "{call}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(said.matches("\"isError\":false").count(), 3, "{said}");
    let model = std::fs::read_to_string(dir.join("lamp.tuml")).unwrap();
    assert!(
        model.contains("Clear, Dark, Blue") && !model.contains("Room"),
        "{model}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_library_applies_json_under_its_limits() {
    let workspace = || Workspace::new([("lamp.tuml", LAMP)]);
    let gateless = Settings {
        gateless: true,
        ..settings()
    };
    let l = Library::open(workspace(), gateless.clone()).unwrap();
    let good = adding("shade: Shade, initially Dark");
    let done = l.apply("lamp.tuml", &good, false).unwrap();
    assert_eq!(done.verdict, Verdict::NotChecked);
    assert!(
        done.text
            .unwrap()
            .contains("A Shade is one of: Clear, Dark.")
    );
    let wrong = l.apply("lamp.tuml", &adding("shade: Shad"), false).unwrap();
    let at = wrong.problems[0].location.as_ref().unwrap();
    assert_eq!(at.file, "patch#/patch/operations/1/Addition/declarations/1");
    // A sentence too deep is refused in JSON as in words.
    let shallow = Settings {
        nesting: 5,
        ..gateless
    };
    let l = Library::open(workspace(), shallow).unwrap();
    let deep = format!(
        "Rule \"r\" for a Lamp:\n  {}the level is at most 3{}.",
        "(".repeat(20),
        ")".repeat(20)
    );
    let deep = answer(json!([{"Addition": {"declarations": [deep]}}]));
    let refused = l.apply("lamp.tuml", &deep, false).unwrap();
    assert_eq!(refused.verdict, Verdict::Fails);
    assert!(refused.problems[0].message.contains("nests more than 5"));
}
