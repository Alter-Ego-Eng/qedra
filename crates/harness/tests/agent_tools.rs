//! The tools of `qed mcp` that make and read files, and the protocol when
//! it is not followed: the server answers and goes on.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

const LAMP: &str = "Model Lamp, version 1.

A Lamp has:
  - level: integer from 0 to 9, initially 0

State machine Life for a Lamp:
  - states: Off (initial), Lit
  - on press, Off becomes Lit
";

struct Agent {
    dir: PathBuf,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Agent {
    fn start(name: &str, gate: &str) -> Agent {
        let dir = std::env::temp_dir().join(format!("qed-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("lamp.tuml"), LAMP).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_qed"))
            .arg("mcp")
            .current_dir(&dir)
            .env("QED_CHECK", gate)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Agent {
            dir,
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
        }
    }

    /// One line sent, and the line answered.
    fn say(&mut self, line: &str) -> Value {
        writeln!(self.stdin, "{line}").unwrap();
        let mut answer = String::new();
        self.stdout.read_line(&mut answer).unwrap();
        serde_json::from_str(&answer).unwrap()
    }

    /// A tool's text, and whether it failed.
    fn call(&mut self, name: &str, args: &Value) -> (String, bool) {
        let v = self.say(
            &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                    "params": {"name": name, "arguments": args}})
            .to_string(),
        );
        let r = &v["result"];
        (
            r["content"][0]["text"].as_str().unwrap().to_string(),
            r["isError"].as_bool().unwrap(),
        )
    }

    /// The input ends, and the server with it.
    fn end(self) {
        let Agent {
            dir,
            mut child,
            stdin,
            ..
        } = self;
        drop(stdin);
        assert!(child.wait().unwrap().success());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn what_is_not_understood_is_answered() {
    let mut a = Agent::start("protocol", "/none");
    let v = a.say("{not json");
    assert_eq!(v["error"]["code"], -32700, "{v}");
    // An empty line and a notification have no answer: the next one is the ping's.
    writeln!(a.stdin).unwrap();
    writeln!(
        a.stdin,
        "{}",
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
    )
    .unwrap();
    let v = a.say(r#"{"jsonrpc": "2.0", "id": "p", "method": "ping"}"#);
    assert_eq!(v, json!({"jsonrpc": "2.0", "id": "p", "result": {}}));
    let v = a.say(r#"{"jsonrpc": "2.0", "id": 2, "method": "resources/list"}"#);
    assert_eq!(v["error"]["code"], -32601, "{v}");
    for (tool, args, said) in [
        ("paint", json!({}), "unknown tool \"paint\""),
        ("render", json!(null), "the argument \"model\" is required"),
        ("render", json!({"model": "/etc/lamp.tuml"}), "stay inside"),
        (
            "generate",
            json!({}),
            "the argument \"profile\" is required",
        ),
        (
            "generate",
            json!({"profile": "../own"}),
            "is not a profile name",
        ),
        (
            "lift",
            json!({"profile": "a b", "dir": "x", "model": "lamp.tuml"}),
            "is not a profile name",
        ),
        (
            "lift",
            json!({"profile": "embedded", "dir": "../x", "model": "lamp.tuml"}),
            "stay inside",
        ),
        ("complete", json!({"text": "Model"}), "\"line\" is required"),
    ] {
        let (text, failed) = a.call(tool, &args);
        assert!(failed && text.contains(said), "{tool} {args}: {text}");
    }
    a.end();
}

/// Generate, see that it is what the model gives, and ask for the edits made
/// to it, of which there are none.
#[test]
fn an_agent_generates_and_lifts() {
    let gate = std::env::var("QED_CHECK")
        .unwrap_or_else(|_| format!("{ROOT}/lean/.lake/build/bin/qed-check"));
    if !std::path::Path::new(&gate).exists() {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let mut a = Agent::start("generate", &gate);
    std::fs::create_dir(a.dir.join("profiles")).unwrap();
    std::fs::copy(
        format!("{ROOT}/profiles/embedded.toml"),
        a.dir.join("profiles/embedded.toml"),
    )
    .unwrap();
    let (text, failed) = a.call("render", &json!({"model": "lamp.tuml"}));
    assert!(!failed && text.contains("Lit"), "{text}");
    let gen_ = json!({"profile": "embedded", "model": "lamp.tuml"});
    let (text, failed) = a.call("generate", &gen_);
    assert!(!failed, "{text}");
    let out = a.dir.join("generated/embedded/lamp");
    assert!(out.is_dir(), "{text}");
    let check = json!({"profile": "embedded", "model": "lamp.tuml", "check": true});
    let (text, failed) = a.call("generate", &check);
    assert!(!failed && !text.contains("differ"), "{text}");
    let lift =
        json!({"profile": "embedded", "dir": "generated/embedded/lamp", "model": "lamp.tuml"});
    let (text, failed) = a.call("lift", &lift);
    assert!(!failed, "{text}");
    let (text, failed) = a.call(
        "conform",
        &json!({"dir": "generated/none", "model": "lamp.tuml"}),
    );
    assert!(!text.contains("conforms"), "{failed} {text}");
    a.end();
}
