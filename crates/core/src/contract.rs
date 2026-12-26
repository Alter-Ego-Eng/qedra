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

use serde_json::{Map, Value, json};

/// The version of the contract.
pub const FORMAT: &str = "qed.v1";

/// The command and the file a result is about, and what the command adds to
/// its result (`applied`, `corrections`, `model`, `text`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub command: String,
    pub file: String,
    pub extra: Map<String, Value>,
}

impl Run {
    pub fn new(command: &str, file: &str) -> Run {
        Run {
            command: command.to_string(),
            file: file.to_string(),
            extra: Map::new(),
        }
    }

    /// Add a field to the result (`applied`, `model`, …).
    pub fn set(&mut self, key: &str, value: Value) {
        self.extra.insert(key.to_string(), value);
    }

    /// The result: the reports' list of problems (a JSON array) wrapped in
    /// the contract's object.
    pub fn result(&self, problems: Value) -> Value {
        let problems = normalised(problems);
        let passes = !problems.iter().any(|p| p["severity"] == "error");
        let mut out = self.extra.clone();
        out.insert("command".into(), json!(self.command));
        out.insert("file".into(), json!(self.file));
        out.insert("format".into(), json!(FORMAT));
        out.insert("passes".into(), json!(passes));
        out.insert("problems".into(), Value::Array(problems));
        Value::Object(out)
    }

    /// [`Run::result`] as printed: pretty JSON with sorted keys, and a
    /// newline.
    pub fn render(&self, problems: Value) -> String {
        text(&self.result(problems))
    }
}

/// A result as the command prints it.
pub fn text(result: &Value) -> String {
    format!("{}\n", serde_json::to_string_pretty(result).expect("json"))
}

/// Every problem of a report, with every key of the contract.
pub fn normalised(problems: Value) -> Vec<Value> {
    match problems {
        Value::Array(items) => items.into_iter().map(problem).collect(),
        Value::Null => Vec::new(),
        other => vec![problem(other)],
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_has_every_key_and_severities_are_lower_case() {
        let v = Run::new("check", "m.tuml").result(json!([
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
        let v = Run::new("check", "m.tuml")
            .result(json!([{"rule": "R", "severity": "Warning", "message": "w"}]));
        assert_eq!(v["passes"], true);
    }
}
