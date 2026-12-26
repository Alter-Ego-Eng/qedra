//! The JSON contract of `qed parse`, `qed check` and `qed apply` with
//! `--format json` (`qed.v1`): one object per run, so programs that build on
//! qed (ink, editors, agents) read one documented shape whatever happened.
//!
//! ```json
//! {"format": "qed.v1", "command": "check", "file": "shop.tuml",
//!  "passes": false, "problems": [...], ...}
//! ```
//!
//! Every problem has the same keys: `rule`, `severity` (`error` or
//! `warning`), `element` (or `null` for a problem reading the text),
//! `message`, `hint` (or `null`), `location` (`{file, line, column}` or
//! `null`) and `fixes` (a list, empty when there is none). Keys are sorted;
//! a change to this shape that removes or renames a key is a new version.

use std::sync::Mutex;

use serde_json::{Map, Value, json};

/// The version of the contract.
pub const FORMAT: &str = "qed.v1";

/// The command and the file of this run, and what a command adds to its
/// result (`applied`, `corrections`, `model`, `text`).
struct Run {
    command: String,
    file: String,
    extra: Map<String, Value>,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);

/// Record the command and the file this run reports on.
pub fn start(command: &str, file: &str) {
    *RUN.lock().expect("one run") = Some(Run {
        command: command.to_string(),
        file: file.to_string(),
        extra: Map::new(),
    });
}

/// Add a field to the result (`applied`, `model`, …).
pub fn set(key: &str, value: Value) {
    if let Some(run) = RUN.lock().expect("one run").as_mut() {
        run.extra.insert(key.to_string(), value);
    }
}

/// Add an item to a list field of the result (`corrections`).
pub fn push(key: &str, value: Value) {
    if let Some(run) = RUN.lock().expect("one run").as_mut() {
        match run.extra.get_mut(key) {
            Some(Value::Array(items)) => items.push(value),
            _ => {
                run.extra.insert(key.to_string(), Value::Array(vec![value]));
            }
        }
    }
}

/// A problem with every key of the contract, from a gate diagnostic or a
/// problem reading the text, as the reports give them.
fn problem(mut p: Value) -> Value {
    let severity = p["severity"]
        .as_str()
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "error".into());
    p["severity"] = Value::String(severity);
    for key in ["element", "hint", "location"] {
        if p.get(key).is_none() {
            p[key] = Value::Null;
        }
    }
    if p.get("fixes").is_none() {
        p["fixes"] = json!([]);
    }
    p
}

/// The result of the run: the reports' list of problems (a JSON array)
/// wrapped in the contract's object.
pub fn result(problems: Value) -> Value {
    let problems: Vec<Value> = match problems {
        Value::Array(items) => items.into_iter().map(problem).collect(),
        Value::Null => Vec::new(),
        other => vec![problem(other)],
    };
    let passes = !problems.iter().any(|p| p["severity"] == "error");
    let run = RUN.lock().expect("one run");
    let mut out = Map::new();
    if let Some(run) = run.as_ref() {
        out.extend(run.extra.clone());
        out.insert("command".into(), json!(run.command));
        out.insert("file".into(), json!(run.file));
    }
    out.insert("format".into(), json!(FORMAT));
    out.insert("passes".into(), json!(passes));
    out.insert("problems".into(), Value::Array(problems));
    Value::Object(out)
}

/// [`result`] as printed: pretty JSON with sorted keys, and a newline.
pub fn render(problems: Value) -> String {
    format!(
        "{}\n",
        serde_json::to_string_pretty(&result(problems)).expect("json")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_has_every_key_and_severities_are_lower_case() {
        start("check", "m.tuml");
        let v = result(json!([
            {"rule": "SM.Reachable", "severity": "Error", "element": "A.B",
             "message": "m", "hint": null},
            {"rule": "Read", "severity": "error", "message": "r",
             "location": {"file": "m.tuml", "line": 1, "column": 2}, "fixes": []},
            {"rule": "R.Hint", "severity": "Warning", "element": "A", "message": "w"},
        ]));
        assert_eq!(v["format"], "qed.v1");
        assert_eq!(v["command"], "check");
        assert_eq!(v["passes"], false);
        for p in v["problems"].as_array().unwrap() {
            for key in [
                "rule", "severity", "element", "message", "hint", "location", "fixes",
            ] {
                assert!(p.get(key).is_some(), "{key} missing in {p}");
            }
        }
        assert_eq!(v["problems"][0]["severity"], "error");
        assert_eq!(v["problems"][2]["severity"], "warning");
        assert_eq!(v["problems"][1]["element"], Value::Null);
    }

    #[test]
    fn warnings_alone_pass() {
        start("check", "m.tuml");
        let v = result(json!([{"rule": "R", "severity": "Warning", "message": "w"}]));
        assert_eq!(v["passes"], true);
    }
}
