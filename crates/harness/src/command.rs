//! Command cartridges (step 49): programs outside qed that generate files
//! from a model, named in a profile (`[commands.plates]`).
//!
//! qed writes one JSON object on the program's standard input:
//! `{"format": "qed.command.v1", "cartridge": NAME, "model": IR,
//! "profile": PROFILE}`, the model with the classes, associations and
//! instances of the models it uses. The program writes one JSON object on
//! its standard output: `{"format": "qed.command.v1", "files": [{"path":
//! P, "text": T} | {"path": P, "base64": B}], "refusals": [{"element": E,
//! "reason": R}]}`, and exits with 0. qed checks the paths, runs the
//! program a second time (always, or only with `--check`) and compares the
//! files byte for byte, so a program that is not deterministic is refused.
//!
//! Step 50 makes the boundary stable: both directions have a JSON Schema
//! (`docs/reference/command-input.v1.schema.json`, `command-output…`),
//! fields are only added within `qed.command.v1`, `{profile_dir}` in a
//! program stands for the profile's directory, `sha256` pins the program,
//! and every broken rule of the output is a [`Problem`] naming its rule, so
//! `qed command-test` can report them all.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use qed_mda::profile::PROFILE_DIR;
use qed_model::ir::Model;
use serde_json::{Value, json};

use crate::Result;

pub const FORMAT: &str = qed_model::canonical::COMMAND_FORMAT;

/// Set by `qed gen --check`: a command with `rerun = "on-check"` then runs
/// twice.
pub static CHECKING: AtomicBool = AtomicBool::new(false);

pub use qed_core::generating::Files;

/// Runs the commands of profiles, for `qed gen`.
pub struct Commands;

impl qed_core::generating::Programs for Commands {
    fn run(
        &self,
        name: &str,
        command: &qed_mda::profile::Command,
        model: &Model,
        profile: &qed_mda::Profile,
    ) -> qed_core::Result<Files> {
        run(name, command, model, profile).map_err(|e| qed_core::Error::Misuse(e.to_string()))
    }
}

/// A rule of the protocol a program broke (step 50): `rule` names it
/// (`command.path`), `at` where in the output (`files[2].path`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub rule: &'static str,
    pub at: String,
    pub message: String,
    /// Reported, but the output is still used.
    pub warning: bool,
}

impl Problem {
    fn error(rule: &'static str, at: impl Into<String>, message: impl Into<String>) -> Problem {
        Problem {
            rule,
            at: at.into(),
            message: message.into(),
            warning: false,
        }
    }
}

/// A refusal of the model by a program: the element and why.
pub type Refusal = (String, String);

/// What a program's output holds, checked against the output schema.
#[derive(Debug, Default)]
pub struct Output {
    pub files: Files,
    pub refusals: Vec<Refusal>,
    pub problems: Vec<Problem>,
}

/// The files the command `name` of `profile` makes from `model`.
pub fn run(
    name: &str,
    command: &qed_mda::profile::Command,
    model: &Model,
    profile: &qed_mda::Profile,
) -> Result<Files> {
    let fail = |p: Problem| format!("command `{name}`: {}", p.message);
    let program = prepare(command, profile).map_err(fail)?;
    let input = input(name, model, profile)?;
    let first = checked(name, launch(&program, command, &input).map_err(fail)?)?;
    let twice = match command.rerun {
        qed_mda::profile::Rerun::Always => true,
        qed_mda::profile::Rerun::OnCheck => CHECKING.load(Ordering::Relaxed),
    };
    if twice {
        let second = checked(name, launch(&program, command, &input).map_err(fail)?)?;
        if let Some(p) = differences(&first, &second).into_iter().next() {
            return Err(fail(p).into());
        }
    }
    Ok(first)
}

/// What qed writes on the program's standard input, in canonical form.
pub fn input(name: &str, model: &Model, profile: &qed_mda::Profile) -> Result<String> {
    let input = json!({
        "format": FORMAT,
        "cartridge": name,
        "model": serde_json::to_value(model)?,
        "profile": serde_json::to_value(profile.to_model())?,
    });
    Ok(qed_model::canonical::to_string(&input)?)
}

/// The program with `{profile_dir}` replaced, once its pinned file is
/// checked against `sha256`.
pub fn prepare(
    command: &qed_mda::profile::Command,
    profile: &qed_mda::Profile,
) -> std::result::Result<Vec<String>, Problem> {
    let resolve = |arg: &str| -> std::result::Result<String, Problem> {
        if !arg.contains(PROFILE_DIR) {
            return Ok(arg.to_string());
        }
        let dir = profile.dir.as_deref().ok_or_else(|| {
            Problem::error(
                "command.program",
                "program",
                format!("{PROFILE_DIR} is used, but the profile was not read from a file"),
            )
        })?;
        Ok(arg.replace(PROFILE_DIR, &dir.to_string_lossy()))
    };
    let program = command
        .program
        .iter()
        .map(|a| resolve(a))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if let Some(expected) = &command.sha256 {
        let file = match &command.pinned {
            Some(f) => resolve(f)?,
            None => program[0].clone(),
        };
        let bytes = std::fs::read(&file).map_err(|e| {
            Problem::error(
                "command.pinned",
                "sha256",
                format!("cannot read the pinned file {file}: {e}"),
            )
        })?;
        let actual = qed_core::sha256::hex(&bytes);
        if &actual != expected {
            return Err(Problem::error(
                "command.pinned",
                "sha256",
                format!(
                    "{file} is not the pinned program: its sha256 is {actual}, the profile pins {expected}; review the change, then pin it with `sha256 = \"{actual}\"`"
                ),
            ));
        }
    }
    Ok(program)
}

/// The output's files, or its first error (a refusal included) as an error.
fn checked(name: &str, out: Vec<u8>) -> Result<Files> {
    let out = output(&out);
    if !out.refusals.is_empty() && out.problems.iter().all(|p| p.warning) {
        let lines: Vec<String> = out
            .refusals
            .iter()
            .map(|(e, r)| format!("  {e}: {r}"))
            .collect();
        return Err(format!("command `{name}` refuses the model:\n{}", lines.join("\n")).into());
    }
    match out.problems.into_iter().find(|p| !p.warning) {
        Some(p) => Err(format!("command `{name}`: {}", p.message).into()),
        None => Ok(out.files),
    }
}

/// The files that differ between two runs, one problem each.
pub fn differences(first: &Files, second: &Files) -> Vec<Problem> {
    let paths: BTreeSet<&String> = first.keys().chain(second.keys()).collect();
    paths
        .into_iter()
        .filter(|p| first.get(*p) != second.get(*p))
        .map(|path| {
            Problem::error(
                "command.deterministic",
                format!("files[{path}]"),
                format!(
                    "the program is not deterministic: two runs on the same input give different {path}; take every choice from the model or the profile (a seed), never from the clock or the system"
                ),
            )
        })
        .collect()
}

/// One run of the program on `input`: what it wrote on its standard output.
pub fn launch(
    program: &[String],
    command: &qed_mda::profile::Command,
    input: &str,
) -> std::result::Result<Vec<u8>, Problem> {
    let io = |e: std::io::Error| Problem::error("command.run", "program", e.to_string());
    let mut child = Command::new(&program[0])
        .args(&program[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            Problem::error(
                "command.run",
                "program",
                format!("cannot run {}: {e}", program[0]),
            )
        })?;
    let mut stdin = child.stdin.take().expect("piped");
    let input = input.to_string();
    let writer = std::thread::spawn(move || {
        // A program that does not read its input closes the pipe early.
        let _ = stdin.write_all(input.as_bytes());
    });
    let mut stdout = child.stdout.take().expect("piped");
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        stdout.read_to_end(&mut out).map(|_| out)
    });
    let mut stderr = child.stderr.take().expect("piped");
    let errors = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stderr.read_to_string(&mut out);
        out
    });
    let deadline = command
        .timeout_seconds
        .map(|s| Instant::now() + Duration::from_secs(s.unsigned_abs()));
    let status = loop {
        if let Some(status) = child.try_wait().map_err(io)? {
            break status;
        }
        if deadline.is_some_and(|d| Instant::now() > d) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Problem::error(
                "command.timeout",
                "program",
                format!(
                    "the program took more than {} seconds; it was stopped",
                    command.timeout_seconds.unwrap_or_default()
                ),
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let _ = writer.join();
    let out = reader
        .join()
        .map_err(|_| Problem::error("command.run", "program", "reading the output failed"))?
        .map_err(io)?;
    let err = errors.join().unwrap_or_default();
    if !status.success() {
        return Err(Problem::error(
            "command.exit",
            "program",
            format!(
                "the program failed ({status}){}",
                if err.trim().is_empty() {
                    String::new()
                } else {
                    format!(":\n{}", err.trim_end())
                }
            ),
        ));
    }
    Ok(out)
}

/// Whether `path` is a relative path inside the output (the schema's
/// `pattern`).
pub fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

/// The keys of the output schema's objects, for the unknown-field warning.
const OUTPUT_KEYS: [&str; 3] = ["format", "files", "refusals"];
const FILE_KEYS: [&str; 3] = ["path", "text", "base64"];
const REFUSAL_KEYS: [&str; 2] = ["element", "reason"];

/// A program's output checked against the output schema
/// (`docs/reference/command-output.v1.schema.json`): every problem, the
/// files and the refusals.
pub fn output(out: &[u8]) -> Output {
    let mut o = Output::default();
    let v: Value = match serde_json::from_slice(out) {
        Ok(v @ Value::Object(_)) => v,
        Ok(_) => {
            o.problems.push(Problem::error(
                "command.json",
                "",
                "the output is not one JSON object",
            ));
            return o;
        }
        Err(e) => {
            o.problems.push(Problem::error(
                "command.json",
                "",
                format!("the output is not one JSON object: {e}"),
            ));
            return o;
        }
    };
    let unknown = |o: &mut Output, v: &Value, keys: &[&str], at: &str| {
        for k in v.as_object().into_iter().flat_map(|m| m.keys()) {
            if !keys.contains(&k.as_str()) {
                o.problems.push(Problem {
                    rule: "command.unknown-field",
                    at: if at.is_empty() {
                        k.clone()
                    } else {
                        format!("{at}.{k}")
                    },
                    message: format!("\"{k}\" is not a field of {FORMAT}; qed ignores it"),
                    warning: true,
                });
            }
        }
    };
    unknown(&mut o, &v, &OUTPUT_KEYS, "");
    if v["format"] != FORMAT {
        o.problems.push(Problem::error(
            "command.format",
            "format",
            format!("the output's format is not \"{FORMAT}\""),
        ));
    }
    match &v["refusals"] {
        Value::Null => {}
        Value::Array(refusals) => {
            for (i, r) in refusals.iter().enumerate() {
                let at = format!("refusals[{i}]");
                unknown(&mut o, r, &REFUSAL_KEYS, &at);
                match (r["element"].as_str(), r["reason"].as_str()) {
                    (Some(e), Some(why)) => o.refusals.push((e.into(), why.into())),
                    _ => o.problems.push(Problem::error(
                        "command.refusals",
                        at,
                        "a refusal is an object with an \"element\" and a \"reason\", both text",
                    )),
                }
            }
        }
        _ => o.problems.push(Problem::error(
            "command.refusals",
            "refusals",
            "\"refusals\" is a list",
        )),
    }
    let Some(files) = v["files"].as_array() else {
        o.problems.push(Problem::error(
            "command.files",
            "files",
            "the output has no \"files\" list",
        ));
        return o;
    };
    for (i, f) in files.iter().enumerate() {
        let at = format!("files[{i}]");
        unknown(&mut o, f, &FILE_KEYS, &at);
        let Some(path) = f["path"].as_str() else {
            o.problems
                .push(Problem::error("command.files", at, "a file has no path"));
            continue;
        };
        if !safe_path(path) {
            o.problems.push(Problem::error(
                "command.path",
                format!("{at}.path"),
                format!("the path \"{path}\" is not a relative path inside the output"),
            ));
            continue;
        }
        let bytes = match (&f["text"], &f["base64"]) {
            (Value::String(t), Value::Null) => t.as_bytes().to_vec(),
            (Value::Null, Value::String(b)) => match base64(b) {
                Some(bytes) => bytes,
                None => {
                    o.problems.push(Problem::error(
                        "command.content",
                        format!("{at}.base64"),
                        format!("{path}: bad base64"),
                    ));
                    continue;
                }
            },
            _ => {
                o.problems.push(Problem::error(
                    "command.content",
                    at,
                    format!("{path}: give either \"text\" or \"base64\", as text"),
                ));
                continue;
            }
        };
        if o.files.insert(path.to_string(), bytes).is_some() {
            o.problems.push(Problem::error(
                "command.duplicate",
                format!("{at}.path"),
                format!("{path} is written twice"),
            ));
        }
    }
    o
}

/// Every name and id in a model's JSON: what a refusal may name.
pub fn element_names(model: &Value, out: &mut BTreeSet<String>) {
    match model {
        Value::Object(o) => {
            for (k, v) in o {
                if let ("name" | "id", Value::String(s)) = (k.as_str(), v) {
                    out.insert(s.clone());
                }
                element_names(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| element_names(v, out)),
        _ => {}
    }
}

/// Standard base64 (RFC 4648, with padding), or `None`.
fn base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let last = bytes.len() / 4;
    for (i, chunk) in bytes.chunks(4).enumerate() {
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        // Padding ends the text: none before the last four.
        if pad > 2 || (pad > 0 && i + 1 != last) {
            return None;
        }
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = n << 6 | value(c)?;
        }
        n <<= 6 * pad as u32;
        let three = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&three[..3 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes_padding() {
        assert_eq!(base64("aGk=").as_deref(), Some(&b"hi"[..]));
        assert_eq!(base64("aGkh").as_deref(), Some(&b"hi!"[..]));
        assert_eq!(base64("aA==").as_deref(), Some(&b"h"[..]));
        assert_eq!(base64("a"), None);
    }

    #[test]
    fn paths_stay_inside_the_output() {
        for bad in ["/etc/x", "../x", "a/../b", "a//b", ""] {
            let out = format!(
                r#"{{"format":"{FORMAT}","files":[{{"path":"{bad}","text":""}}],"refusals":[]}}"#
            );
            assert!(checked("t", out.into_bytes()).is_err(), "{bad}");
            assert!(!safe_path(bad), "{bad}");
        }
    }

    /// The keys the checker knows are the schema's.
    #[test]
    fn the_checker_follows_the_output_schema() {
        let schema = qed_model::canonical::command_output_schema();
        let keys = |v: &Value| -> Vec<String> {
            let mut k: Vec<String> = v["properties"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect();
            k.sort();
            k
        };
        let sorted = |k: &[&str]| -> Vec<String> {
            let mut k: Vec<String> = k.iter().map(|s| s.to_string()).collect();
            k.sort();
            k
        };
        assert_eq!(keys(&schema), sorted(&OUTPUT_KEYS));
        assert_eq!(keys(&schema["$defs"]["File"]), sorted(&FILE_KEYS));
        assert_eq!(keys(&schema["$defs"]["Refusal"]), sorted(&REFUSAL_KEYS));
        assert_eq!(schema["properties"]["format"]["const"], FORMAT);
    }

    #[test]
    fn every_problem_is_reported_with_its_rule() {
        let out = br#"{"format":"qed.command.v0","files":[
            {"path":"a.txt","text":"a"},
            {"path":"a.txt","text":"b"},
            {"path":"../x","text":""},
            {"path":"b.bin","base64":"%%"},
            {"path":"c.txt"},
            {"path":"d.txt","text":"d","mode":"755"}],
            "refusals":[{"element":"Home"}], "extra": 1}"#;
        let o = output(out);
        let rules: Vec<&str> = o.problems.iter().map(|p| p.rule).collect();
        for rule in [
            "command.format",
            "command.duplicate",
            "command.path",
            "command.content",
            "command.refusals",
            "command.unknown-field",
        ] {
            assert!(rules.contains(&rule), "{rule}: {:?}", o.problems);
        }
        assert!(
            o.problems
                .iter()
                .any(|p| p.at == "files[5].mode" && p.warning)
        );
        assert!(o.problems.iter().any(|p| p.at == "files[2].path"));
        assert_eq!(output(b"[]").problems[0].rule, "command.json");
    }

    #[test]
    fn refusals_are_errors() {
        let out = format!(
            r#"{{"format":"{FORMAT}","files":[],"refusals":[{{"element":"Home","reason":"no rooms"}}]}}"#
        );
        let e = checked("t", out.into_bytes()).unwrap_err().to_string();
        assert!(e.contains("Home: no rooms"), "{e}");
    }
}
