//! `qed lsp` driven as an editor drives it: open a model, get diagnostics,
//! completion, hover, definition and the outline; then a patch, completed
//! with the names of the model it names.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: u64,
}

impl Client {
    fn start() -> Client {
        Client::with_gate("/nonexistent/qed-check")
    }

    fn with_gate(gate: &str) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qed"))
            .arg("lsp")
            .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .env("QED_CHECK", gate)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Client {
            child,
            stdin,
            stdout,
            id: 0,
        }
    }

    fn send(&mut self, v: &Value) {
        let body = v.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        self.stdin.flush().unwrap();
    }

    fn receive(&mut self) -> Value {
        let mut length = 0;
        loop {
            let mut line = String::new();
            self.stdout.read_line(&mut line).unwrap();
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(v) = line.strip_prefix("Content-Length:") {
                length = v.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        self.stdout.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let id = self.id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let m = self.receive();
            if m["id"] == id {
                return m["result"].clone();
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    fn diagnostics(&mut self) -> Value {
        loop {
            let m = self.receive();
            if m["method"] == "textDocument/publishDiagnostics" {
                return m["params"]["diagnostics"].clone();
            }
        }
    }
}

const LAMP: &str = "Model Lamp, version 1.

An Alarm is one of: None, Fault.

A Lamp has:
  - brightness level: integer from 0 to 9, initially 0
    > How bright the lamp is.
  - alarm: Alarm, initially None

State machine Life for a Lamp:
  - states: Off (initial), Lit
  - on press, Off becomes Lit
";

fn labels(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_model_in_an_editor() {
    let mut c = Client::start();
    let caps = c.request("initialize", json!({"rootUri": null, "capabilities": {}}));
    assert_eq!(caps["capabilities"]["hoverProvider"], true);
    c.notify("initialized", json!({}));

    let uri = "file:///tmp/qed-lsp-test/lamp.tuml";
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "tuml", "version": 1, "text": LAMP}}),
    );
    assert_eq!(c.diagnostics(), json!([]));

    // Two broken declarations: two diagnostics.
    let broken = LAMP
        .replace(
            "An Alarm is one of: None, Fault.",
            "An Alarm is one of None, Fault.",
        )
        .replace("Off becomes Lit", "Off turns Lit");
    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": broken}]}),
    );
    let d = c.diagnostics();
    assert_eq!(d.as_array().unwrap().len(), 2, "{d:#}");
    assert_eq!(d[1]["range"]["start"], json!({"line": 11, "character": 18}));

    // Back to the valid text, then complete after "Off " on line 12.
    let typing = LAMP.replace("  - on press, Off becomes Lit\n", "  - on press, Off \n");
    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 3}, "contentChanges": [{"text": LAMP}]}),
    );
    c.diagnostics();
    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 4}, "contentChanges": [{"text": typing}]}),
    );
    c.diagnostics();
    let items = c.request(
        "textDocument/completion",
        json!({"textDocument": {"uri": uri}, "position": {"line": 11, "character": 18}}),
    );
    assert_eq!(labels(&items), ["stays", "becomes"]);

    // A target state: the states of the machine (names from the last valid text).
    let typing = LAMP.replace("Off becomes Lit", "Off becomes ");
    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 5}, "contentChanges": [{"text": typing}]}),
    );
    c.diagnostics();
    let items = c.request(
        "textDocument/completion",
        json!({"textDocument": {"uri": uri}, "position": {"line": 11, "character": 26}}),
    );
    let l = labels(&items);
    assert!(
        l.contains(&"Off".to_string()) && l.contains(&"Lit".to_string()),
        "{l:?}"
    );
    assert!(!l.contains(&"Lamp".to_string()), "{l:?}");

    c.notify(
        "textDocument/didChange",
        json!({"textDocument": {"uri": uri, "version": 6}, "contentChanges": [{"text": LAMP}]}),
    );
    c.diagnostics();
    // Hover on "level" in "brightness level": the whole attribute.
    let h = c.request(
        "textDocument/hover",
        json!({"textDocument": {"uri": uri}, "position": {"line": 5, "character": 16}}),
    );
    let md = h["contents"]["value"].as_str().unwrap();
    assert!(md.contains("**brightness level** (attribute)"), "{md}");
    assert!(md.contains("How bright the lamp is."), "{md}");
    // Definition of "Alarm" in "alarm: Alarm": the enumeration, line 3.
    let d = c.request(
        "textDocument/definition",
        json!({"textDocument": {"uri": uri}, "position": {"line": 7, "character": 13}}),
    );
    assert_eq!(d["range"]["start"]["line"], 2, "{d:#}");
    let s = c.request(
        "textDocument/documentSymbol",
        json!({"textDocument": {"uri": uri}}),
    );
    let names: Vec<&str> = s
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    for n in ["Alarm", "Lamp", "brightness level", "Life", "Lit"] {
        assert!(names.contains(&n), "{n} in {names:?}");
    }

    // A patch for the open model: names come from it.
    let puri = "file:///tmp/qed-lsp-test/brighter.tpatch";
    let patch = "Patch for Lamp, version 1.\n\nRemove from a Lamp:\n  - ";
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": puri, "languageId": "tpatch", "version": 1, "text": patch}}),
    );
    assert_eq!(c.diagnostics().as_array().unwrap().len(), 1);
    let items = c.request(
        "textDocument/completion",
        json!({"textDocument": {"uri": puri}, "position": {"line": 3, "character": 4}}),
    );
    let l = labels(&items);
    assert!(l.contains(&"brightness level".to_string()), "{l:?}");
    assert!(l.contains(&"Rule".to_string()), "{l:?}");

    c.request("shutdown", Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}

#[test]
fn the_gate_runs_on_save() {
    let gate = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../lean/.lake/build/bin/qed-check"
    );
    if !std::path::Path::new(gate).exists() {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let mut c = Client::with_gate(gate);
    c.request("initialize", json!({"rootUri": null, "capabilities": {}}));
    let uri = "file:///tmp/qed-lsp-test/lamp.tuml";
    // A transition that takes the level out of its range.
    let text = LAMP.replace(
        "  - on press, Off becomes Lit\n",
        "  - on press, Off becomes Lit, then set the brightness level to 12\n",
    );
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "tuml", "version": 1, "text": text}}),
    );
    let d = c.diagnostics();
    let d = d.as_array().unwrap();
    assert!(
        d.iter()
            .any(|x| x["code"] == "R.EffectRange" && x["range"]["start"]["line"] == 11),
        "{d:#?}"
    );
    c.request("shutdown", Value::Null);
    c.notify("exit", Value::Null);
}

/// Apply one text edit (single line ranges) to a text.
fn apply_edit(text: &str, edit: &Value) -> String {
    let start = &edit["range"]["start"];
    let end = &edit["range"]["end"];
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let l = start["line"].as_u64().unwrap() as usize;
    assert_eq!(l as u64, end["line"].as_u64().unwrap());
    let chars: Vec<char> = lines[l].chars().collect();
    let (a, b) = (
        start["character"].as_u64().unwrap() as usize,
        end["character"].as_u64().unwrap() as usize,
    );
    let new = edit["newText"].as_str().unwrap();
    lines[l] = format!(
        "{}{new}{}",
        chars[..a].iter().collect::<String>(),
        chars[b..].iter().collect::<String>()
    );
    lines.join("\n") + "\n"
}

#[test]
fn quick_fixes() {
    let mut c = Client::start();
    c.request("initialize", json!({"rootUri": null, "capabilities": {}}));
    let uri = "file:///tmp/qed-lsp-test/fix.tuml";
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "tuml", "version": 1, "text": LAMP}}),
    );
    c.diagnostics();
    let fix = |c: &mut Client, broken: &str, title: &str| -> String {
        c.notify(
            "textDocument/didChange",
            json!({"textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": broken}]}),
        );
        let d = c.diagnostics();
        let actions = c.request(
            "textDocument/codeAction",
            json!({"textDocument": {"uri": uri}, "range": d[0]["range"], "context": {"diagnostics": d}}),
        );
        let titles: Vec<&str> = actions
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["title"].as_str().unwrap())
            .collect();
        let a = actions
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["title"] == title)
            .unwrap_or_else(|| panic!("no {title:?} in {titles:?}"));
        apply_edit(broken, &a["edit"]["changes"][uri][0])
    };
    // A misspelt state: the nearest state, or a new one.
    let broken = LAMP.replace("Off becomes Lit", "Off becomes Lti");
    assert_eq!(fix(&mut c, &broken, "Change to \"Lit\""), LAMP);
    let added = fix(&mut c, &broken, "Add the state Lti to the state machine");
    assert!(
        added.contains("  - states: Off (initial), Lit, Lti\n"),
        "{added}"
    );
    qed_model::tuml::parse(&added).unwrap();
    // A misspelt attribute in an effect.
    let effect = LAMP.replace(
        "Off becomes Lit",
        "Off becomes Lit, then set the brightness level to 1",
    );
    let broken = effect.replace("the brightness level", "the brightnes level");
    assert_eq!(
        fix(&mut c, &broken, "Change to \"brightness level\""),
        effect
    );
    let added = fix(
        &mut c,
        &broken,
        "Add the attribute \"brightnes level\" to Lamp (an integer: change the type if needed)",
    );
    assert!(
        added.contains("  - alarm: Alarm, initially None\n  - brightnes level: integer\n"),
        "{added}"
    );
    qed_model::tuml::parse(&added).unwrap();
    // A missing word: the grammar allows only one.
    let broken = LAMP.replace("An Alarm is one of: None", "An Alarm is one: None");
    assert_eq!(fix(&mut c, &broken, "Insert \"of\""), LAMP);
    c.request("shutdown", Value::Null);
    c.notify("exit", Value::Null);
}

#[test]
fn a_shorter_phrase_is_a_hint_with_a_quick_fix() {
    let mut c = Client::start();
    c.request("initialize", json!({"rootUri": null, "capabilities": {}}));
    let uri = "file:///tmp/qed-lsp-test/hint.tuml";
    let text = format!(
        "{LAMP}\nRule \"dim\" for a Lamp:\n  the brightness level is less than or equal to 9.\n"
    );
    c.notify(
        "textDocument/didOpen",
        json!({"textDocument": {"uri": uri, "languageId": "tuml", "version": 1, "text": text}}),
    );
    let d = c.diagnostics();
    let hint = d
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["severity"] == 4)
        .unwrap_or_else(|| panic!("no hint in {d}"));
    let actions = c.request(
        "textDocument/codeAction",
        json!({"textDocument": {"uri": uri}, "range": hint["range"], "context": {"diagnostics": [hint]}}),
    );
    let a = &actions[0];
    assert_eq!(a["title"], "Write \"is at most\"");
    let fixed = apply_edit(&text, &a["edit"]["changes"][uri][0]);
    assert!(
        fixed.ends_with("  the brightness level is at most 9.\n"),
        "{fixed}"
    );
}

/// A patch whose model is not open: it is found in the workspace by its
/// name, in a folder whose name an address has to escape, and never among
/// what is generated.
#[test]
fn a_patch_finds_its_model_in_the_workspace() {
    let root = std::env::temp_dir().join(format!("qed-lsp-workspace-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let models = root.join("modèles du port");
    let generated = root.join("generated");
    for dir in [&models, &generated] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(models.join("lamp.tuml"), LAMP).unwrap();
    std::fs::write(
        generated.join("lamp.tuml"),
        LAMP.replace("brightness level", "generated level"),
    )
    .unwrap();
    let mut c = Client::start();
    let base = format!("file://{}", root.display());
    c.request("initialize", json!({"rootUri": base, "capabilities": {}}));
    let uri = format!("{base}/mod%C3%A8les%20du%20port/dim.tpatch");
    let open = |uri: &str, text: &str| json!({"textDocument": {"uri": uri, "languageId": "tpatch", "version": 1, "text": text}});
    let patch = "Patch for Lamp, version 1.\n\nRemove from a Lamp:\n  - brightness level\n";
    c.notify("textDocument/didOpen", open(&uri, patch));
    c.diagnostics();
    let at = json!({"textDocument": {"uri": uri}, "position": {"line": 3, "character": 8}});
    let d = c.request("textDocument/definition", at.clone());
    let found = d["uri"].as_str().unwrap_or_default();
    assert!(
        found.ends_with("/mod%C3%A8les%20du%20port/lamp.tuml"),
        "{d:#}"
    );
    assert_eq!(d["range"]["start"]["line"], 5, "{d:#}");

    // Once closed, nothing is known of it.
    c.notify(
        "textDocument/didClose",
        json!({"textDocument": {"uri": uri}}),
    );
    assert_eq!(c.request("textDocument/definition", at), Value::Null);

    // An address that is not escaped as it should be stops nothing, and a
    // request the server does not know is answered with an error.
    c.notify("textDocument/didOpen", open("file:///tmp/50%é%4", patch));
    c.diagnostics();
    c.send(&json!({"jsonrpc": "2.0", "id": 900, "method": "textDocument/rename", "params": {}}));
    let answer = c.receive();
    assert_eq!(answer["id"], 900);
    assert_eq!(answer["error"]["code"], -32601, "{answer:#}");
    c.request("shutdown", Value::Null);
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}
