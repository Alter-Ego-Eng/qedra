//! `qed mcp`: a Model Context Protocol server over standard input and output
//! (newline-delimited JSON-RPC), so coding agents (Claude Code, Gemini CLI,
//! Codex and others) use qed's own operations instead of editing models and
//! generated files as plain text.
//!
//! Each tool runs the matching `qed` command, so an agent sees exactly what a
//! person sees on the command line. The tools, their descriptions and the
//! JSON Schemas of their parameters come from `model/self/commands.tuml`
//! (`crate::commands`, step 56d); answering them is written here. Paths are
//! relative to the directory the server runs in (the project), and may not
//! leave it. The instructions sent at initialisation are
//! `integrations/instructions.md`, the same text as the skill, AGENTS.md and
//! GEMINI.md (`qed agent-files`).

use std::io::{BufRead, Write};
use std::path::{Component, Path};
use std::process::Command;

use qed_model::tuml::{self, Expected};
use serde_json::{Value, json};

use crate::Result;

pub const INSTRUCTIONS: &str = include_str!("../../../integrations/instructions.md");

/// A path argument: relative, inside the project.
fn inside(args: &Value, key: &str) -> std::result::Result<String, String> {
    let p = args[key]
        .as_str()
        .ok_or(format!("the argument {key:?} is required"))?;
    relative(p)
}

/// A path relative to the project that stays inside it.
fn relative(p: &str) -> std::result::Result<String, String> {
    let path = Path::new(p);
    if path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!(
            "{p}: paths are relative to the project and stay inside it"
        ));
    }
    Ok(p.to_string())
}

/// Run `qed` with arguments; the text result and whether the tool failed.
/// Exit status 1 is a verdict (the gate found errors), not a failure.
fn qed(args: &[&str]) -> (String, bool) {
    let exe = std::env::current_exe().unwrap_or_else(|_| "qed".into());
    match Command::new(exe).args(args).output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            let err = String::from_utf8_lossy(&out.stderr);
            if !err.trim().is_empty() {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&err);
            }
            let code = out.status.code().unwrap_or(2);
            // A change that waits for an approval is an answer too.
            (text, code > 1 && code != i32::from(crate::owners::AWAITING))
        }
        Err(e) => (format!("cannot run qed: {e}"), true),
    }
}

/// A patch argument, written to a temporary file for the command line.
struct TempPatch(std::path::PathBuf);

impl TempPatch {
    fn new(text: &str) -> std::io::Result<TempPatch> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "qed-mcp-{}-{}.tpatch",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&p, text)?;
        Ok(TempPatch(p))
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap_or_default()
    }
}

impl Drop for TempPatch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The models as the agent has read them, by path (step 61a): what a patch
/// it then sends was written against. It costs the agent nothing.
#[derive(Default)]
struct Seen(std::collections::BTreeMap<String, String>);

impl Seen {
    /// The agent reads the model now.
    fn reads(&mut self, model: &str) {
        match std::fs::read_to_string(model) {
            Ok(text) => self.0.insert(model.to_string(), text),
            Err(_) => self.0.remove(model),
        };
    }

    /// The model as the agent had read it, as a file for `--base`.
    fn base(&self, model: &str) -> std::io::Result<Option<TempPatch>> {
        self.0.get(model).map(|t| TempPatch::new(t)).transpose()
    }

    /// The agent's patch is applied: what it knows of the model is what it
    /// had read with the patch, not what others have changed meanwhile.
    fn applies(&mut self, model: &str, patch: &str) {
        let after = match self.0.get(model) {
            Some(read) => crate::patching::after(model, read, patch),
            None => return,
        };
        match after {
            Some(text) => self.0.insert(model.to_string(), text),
            None => self.0.remove(model),
        };
    }
}

fn call(name: &str, args: &Value, seen: &mut Seen) -> std::result::Result<(String, bool), String> {
    let flag = |k: &str| args[k].as_bool().unwrap_or(false);
    Ok(match name {
        "context" => {
            let detail = args["detail"].as_str().unwrap_or("summary");
            let model = inside(args, "model")?;
            seen.reads(&model);
            qed(&["context", &model, "--detail", detail])
        }
        "ask" => {
            let model = inside(args, "model")?;
            let question = args["question"]
                .as_str()
                .ok_or("the argument \"question\" is required")?;
            if question.starts_with("--") {
                return Err("a question starts with a word, such as Which".into());
            }
            let limit = args["limit"].as_u64().map(|n| n.to_string());
            let mut a = vec!["ask", &model, question];
            if let Some(n) = &limit {
                a.extend(["--limit", n]);
            }
            qed(&a)
        }
        "grammar" => {
            let kind = args["kind"]
                .as_str()
                .ok_or("the argument \"kind\" is required")?;
            if args["model"].is_string() {
                qed(&["grammar", kind, "--vocabulary", &inside(args, "model")?])
            } else {
                qed(&["grammar", kind])
            }
        }
        "check" => {
            let model = inside(args, "model")?;
            let mut a = vec![
                "check".to_string(),
                model,
                "--format".into(),
                "markdown".into(),
            ];
            for p in args["profiles"].as_array().into_iter().flatten() {
                let p = p.as_str().unwrap_or_default();
                if p.is_empty()
                    || !p
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    return Err(format!("{p:?} is not a profile name"));
                }
                a.extend(["--profile".into(), p.to_string()]);
            }
            for f in args["profile_files"].as_array().into_iter().flatten() {
                let f = f.as_str().ok_or("a profile file is a path")?;
                a.extend(["--profile-file".into(), relative(f)?]);
            }
            let a: Vec<&str> = a.iter().map(String::as_str).collect();
            qed(&a)
        }
        "apply" => {
            let model = inside(args, "model")?;
            let patch = TempPatch::new(
                args["patch"]
                    .as_str()
                    .ok_or("the argument \"patch\" is required")?,
            )
            .map_err(|e| e.to_string())?;
            let mut a = vec![
                "apply",
                &model,
                patch.path(),
                "--fix",
                "--format",
                "markdown",
            ];
            if flag("dry_run") {
                a.push("--dry-run");
            }
            let base = seen.base(&model).map_err(|e| e.to_string())?;
            if let Some(base) = &base {
                a.extend(["--base", base.path()]);
            }
            let before = std::fs::read_to_string(&model).ok();
            let done = qed(&a);
            if before != std::fs::read_to_string(&model).ok() {
                seen.applies(&model, args["patch"].as_str().unwrap_or_default());
            }
            done
        }
        "may" => {
            let model = inside(args, "model")?;
            let patch = args["patch"]
                .as_str()
                .ok_or("the argument \"patch\" is required")?;
            let patch = TempPatch::new(patch).map_err(|e| e.to_string())?;
            qed(&["may", &model, "--patch", patch.path()])
        }
        "plan" => {
            let model = inside(args, "model")?;
            let text = args["patch"]
                .as_str()
                .ok_or("the argument \"patch\" is required")?;
            // It says what the agent had read, when that is known.
            let ws = qed_core::Workspace::on_disk();
            let written = match seen.0.get(&model) {
                Some(read) => qed_core::applying::record(&ws, &model, read, text).ok(),
                None => None,
            };
            let patch =
                TempPatch::new(written.as_deref().unwrap_or(text)).map_err(|e| e.to_string())?;
            let mut a = vec![
                "plan".to_string(),
                model,
                patch.path().into(),
                "--fix".into(),
            ];
            for p in args["profiles"].as_array().into_iter().flatten() {
                let p = p.as_str().unwrap_or_default();
                if p.is_empty()
                    || !p
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    return Err(format!("{p:?} is not a profile name"));
                }
                a.extend(["--profile".into(), p.to_string()]);
            }
            let a: Vec<&str> = a.iter().map(String::as_str).collect();
            let (text, failed) = qed(&a);
            (text.replace(patch.path(), "the patch"), failed)
        }
        "apply_all" => {
            let model = inside(args, "model")?;
            let texts = args["patches"]
                .as_array()
                .filter(|p| !p.is_empty())
                .ok_or("the argument \"patches\" is required")?;
            let ws = qed_core::Workspace::on_disk();
            let mut patches = Vec::new();
            for p in texts {
                let p = p.as_str().ok_or("a patch is a text")?;
                // Each says what the agent had read, when that is known.
                let written = match seen.0.get(&model) {
                    Some(read) => qed_core::applying::record(&ws, &model, read, p).ok(),
                    None => None,
                };
                let written = written.as_deref().unwrap_or(p);
                patches.push(TempPatch::new(written).map_err(|e| e.to_string())?);
            }
            let mut a = vec!["apply", &model];
            a.extend(patches.iter().map(TempPatch::path));
            a.extend(["--fix", "--format", "markdown"]);
            if flag("dry_run") {
                a.push("--dry-run");
            }
            let before = std::fs::read_to_string(&model).ok();
            let (mut text, failed) = qed(&a);
            if before != std::fs::read_to_string(&model).ok() {
                // What the agent knows of the model: what it had read, with
                // those of its patches that are applied, in their order.
                let applied = |l: &str| {
                    let mut all = patches.iter();
                    all.position(|p| l == format!("qed: {}: applied", p.path()))
                };
                for i in text.lines().filter_map(applied) {
                    seen.applies(&model, texts[i].as_str().unwrap_or_default());
                }
            }
            // The files are this server's: a patch is called by its place.
            for (i, p) in patches.iter().enumerate() {
                text = text.replace(p.path(), &format!("patch {}", i + 1));
            }
            (text, failed)
        }
        "review" => {
            let model = inside(args, "model")?;
            let patch = TempPatch::new(
                args["patch"]
                    .as_str()
                    .ok_or("the argument \"patch\" is required")?,
            )
            .map_err(|e| e.to_string())?;
            let review = TempPatch::new("").map_err(|e| e.to_string())?;
            let mut a = vec![
                "apply",
                &model,
                patch.path(),
                "--dry-run",
                "--format",
                "markdown",
                "--review",
                review.path(),
            ];
            let base = seen.base(&model).map_err(|e| e.to_string())?;
            if let Some(base) = &base {
                a.extend(["--base", base.path()]);
            }
            let (text, failed) = qed(&a);
            match std::fs::read_to_string(review.path()) {
                Ok(page) if !page.is_empty() => (page, failed),
                _ => (text, true),
            }
        }
        "render" => {
            let model = inside(args, "model")?;
            seen.reads(&model);
            qed(&["render", &model])
        }
        "generate" => {
            let profile = args["profile"]
                .as_str()
                .ok_or("the argument \"profile\" is required")?;
            if !profile
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(format!("{profile:?} is not a profile name"));
            }
            let mut a = vec!["gen".to_string(), profile.to_string()];
            if args["model"].is_string() {
                a.extend(["--model".into(), inside(args, "model")?]);
            }
            if flag("check") {
                a.push("--check".into());
            }
            let a: Vec<&str> = a.iter().map(String::as_str).collect();
            qed(&a)
        }
        "lift" => {
            let profile = args["profile"]
                .as_str()
                .ok_or("the argument \"profile\" is required")?;
            if !profile
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(format!("{profile:?} is not a profile name"));
            }
            let (dir, model) = (inside(args, "dir")?, inside(args, "model")?);
            qed(&["lift", &dir, "--model", &model, "--profile", profile])
        }
        "conform" => {
            let (dir, model) = (inside(args, "dir")?, inside(args, "model")?);
            qed(&["conform", &dir, "--model", &model])
        }
        "complete" => {
            let text = args["text"]
                .as_str()
                .ok_or("the argument \"text\" is required")?;
            let line = args["line"]
                .as_u64()
                .ok_or("the argument \"line\" is required")? as u32;
            let column = args["column"]
                .as_u64()
                .ok_or("the argument \"column\" is required")? as u32;
            let expected = tuml::expected_at(text, line, column, flag("patch"));
            let list: Vec<String> = expected
                .iter()
                .map(|e| match e {
                    Expected::Word(w) => format!("\"{w}\""),
                    Expected::Symbol(s) => format!("\"{s}\""),
                    Expected::Upper(what) | Expected::Name(what) => what.clone(),
                    Expected::End => "the end of the text".into(),
                })
                .collect();
            (
                if list.is_empty() {
                    "nothing: the text before this position does not follow the grammar".into()
                } else {
                    format!("expected: {}", list.join(", "))
                },
                false,
            )
        }
        other => return Err(format!("unknown tool {other:?}")),
    })
}

fn respond(out: &mut impl Write, id: &Value, result: Value) -> Result<()> {
    writeln!(
        out,
        "{}",
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    )?;
    out.flush()?;
    Ok(())
}

/// Run the server until the input ends.
pub fn run() -> Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    let mut seen = Seen::default();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                writeln!(
                    out,
                    "{}",
                    json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})
                )?;
                continue;
            }
        };
        let Some(id) = msg.get("id").filter(|id| !id.is_null()) else {
            continue; // a notification
        };
        let params = &msg["params"];
        match msg["method"].as_str().unwrap_or_default() {
            "initialize" => respond(
                &mut out,
                id,
                json!({
                    "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "qed", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }),
            )?,
            "ping" => respond(&mut out, id, json!({}))?,
            "tools/list" => respond(
                &mut out,
                id,
                json!({"tools": crate::commands::tools_json()}),
            )?,
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let args = if params["arguments"].is_object() {
                    params["arguments"].clone()
                } else {
                    json!({})
                };
                let (text, is_error) = match call(name, &args, &mut seen) {
                    Ok(r) => r,
                    Err(e) => (e, true),
                };
                respond(
                    &mut out,
                    id,
                    json!({"content": [{"type": "text", "text": text}], "isError": is_error}),
                )?;
            }
            method => writeln!(
                out,
                "{}",
                json!({"jsonrpc": "2.0", "id": id,
                       "error": {"code": -32601, "message": format!("unsupported: {method}")}})
            )?,
        }
        out.flush()?;
    }
    Ok(())
}
