//! `qed mcp`: a Model Context Protocol server over standard input and output
//! (newline-delimited JSON-RPC), so coding agents (Claude Code, Gemini CLI,
//! Codex and others) use qed's own operations instead of editing models and
//! generated files as plain text.
//!
//! Each tool runs the matching `qed` command, so an agent sees exactly what a
//! person sees on the command line. Paths are relative to the directory the
//! server runs in (the project), and may not leave it. The instructions sent
//! at initialisation are `integrations/instructions.md`, the same text as the
//! skill, AGENTS.md and GEMINI.md (`qed agent-files`).

use std::io::{BufRead, Write};
use std::path::{Component, Path};
use std::process::Command;

use qed_model::tuml::{self, Expected};
use serde_json::{Value, json};

use crate::Result;

pub const INSTRUCTIONS: &str = include_str!("../../../integrations/instructions.md");

/// The tools, with JSON Schemas of their arguments.
fn tools() -> Value {
    let path = |what: &str| json!({"type": "string", "description": what});
    json!([
        {
            "name": "context",
            "description": "The model as an LLM should read it: structure (no descriptions), summary (first sentence of each description) or full.",
            "inputSchema": {"type": "object", "required": ["model"], "properties": {
                "model": path("the .tuml model, relative to the project"),
                "detail": {"type": "string", "enum": ["structure", "summary", "full"], "default": "summary"}
            }}
        },
        {
            "name": "grammar",
            "description": "The grammar (EBNF) of models or patches. With a model, patch targets are restricted to that model's names.",
            "inputSchema": {"type": "object", "required": ["kind"], "properties": {
                "kind": {"type": "string", "enum": ["model", "patch", "target"]},
                "model": path("a .tuml model whose names the grammar uses")
            }}
        },
        {
            "name": "check",
            "description": "Run the Lean gate on a model: every problem, with its line, the rule broken and a fix. With profiles, also what their lowering, platform gate and generators refuse, in the same report.",
            "inputSchema": {"type": "object", "required": ["model"], "properties": {
                "model": path("the .tuml model (or IR JSON, platform or target model)"),
                "profiles": {"type": "array", "items": {"type": "string"}, "description": "profiles to check against, such as embedded, hardware, wasm, local, cloud"},
                "profile_files": {"type": "array", "items": {"type": "string"}, "description": "profile files to check against, kept anywhere in the project (as `qed gen --profile-file`)"}
            }}
        },
        {
            "name": "apply",
            "description": "Apply a patch to a model. Misspelled names with one plausible correction are corrected first (and reported). The model file is rewritten only if the patch follows the grammar and the gate accepts the result; otherwise every problem is returned, with fixes. dry_run returns the patched model without writing it.",
            "inputSchema": {"type": "object", "required": ["model", "patch"], "properties": {
                "model": path("the .tuml model to change"),
                "patch": {"type": "string", "description": "the patch text, starting with `Patch for NAME, version N.`"},
                "dry_run": {"type": "boolean", "default": false}
            }}
        },
        {
            "name": "review",
            "description": "The review page of a patch, without applying it: every changed element as sentences, and diagrams before and after (Markdown with Mermaid).",
            "inputSchema": {"type": "object", "required": ["model", "patch"], "properties": {
                "model": path("the .tuml model"),
                "patch": {"type": "string", "description": "the patch text"}
            }}
        },
        {
            "name": "render",
            "description": "The documentation page of a model (Markdown with Mermaid diagrams).",
            "inputSchema": {"type": "object", "required": ["model"], "properties": {
                "model": path("the .tuml model")
            }}
        },
        {
            "name": "generate",
            "description": "Generate the artifacts of a profile (profiles/PROFILE.toml) into generated/; check compares with the committed files instead of writing.",
            "inputSchema": {"type": "object", "required": ["profile"], "properties": {
                "profile": {"type": "string", "description": "a profile name, such as local, cloud, embedded, hardware, wasm"},
                "model": path("the .tuml model (for deployment profiles)"),
                "check": {"type": "boolean", "default": false}
            }}
        },
        {
            "name": "lift",
            "description": "Lift edits someone made to generated code (DIR, such as generated/embedded/pump) back into a patch of the model, checked by regeneration and the gate; edits with no counterpart in the model are refused with their model element. Apply the patch with the apply tool.",
            "inputSchema": {"type": "object", "required": ["dir", "model", "profile"], "properties": {
                "dir": path("the generated directory, as generated/PROFILE/NAME"),
                "model": path("the .tuml model it was generated from"),
                "profile": {"type": "string", "description": "the profile it was generated with"}
            }}
        },
        {
            "name": "conform",
            "description": "Run tests derived from the model on the embedded C in DIR (as generated, or edited) and on the model's interpreter; report the shortest test where they differ. Use it after an edit of generated C that the lift refuses: does the code still behave as the model?",
            "inputSchema": {"type": "object", "required": ["dir", "model"], "properties": {
                "dir": path("the directory with the C, as generated/embedded/NAME"),
                "model": path("the .tuml model")
            }}
        },
        {
            "name": "complete",
            "description": "What the grammar allows at a position of a model or patch text (1-based line and column): words, symbols, and kinds of names.",
            "inputSchema": {"type": "object", "required": ["text", "line", "column"], "properties": {
                "text": {"type": "string"},
                "line": {"type": "integer", "minimum": 1},
                "column": {"type": "integer", "minimum": 1},
                "patch": {"type": "boolean", "default": false}
            }}
        }
    ])
}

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
            (text, code > 1)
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

fn call(name: &str, args: &Value) -> std::result::Result<(String, bool), String> {
    let flag = |k: &str| args[k].as_bool().unwrap_or(false);
    Ok(match name {
        "context" => {
            let detail = args["detail"].as_str().unwrap_or("summary");
            qed(&["context", &inside(args, "model")?, "--detail", detail])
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
            let (text, failed) = qed(&a);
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
            let (text, failed) = qed(&[
                "apply",
                &model,
                patch.path(),
                "--dry-run",
                "--format",
                "markdown",
                "--review",
                review.path(),
            ]);
            match std::fs::read_to_string(review.path()) {
                Ok(page) if !page.is_empty() => (page, failed),
                _ => (text, true),
            }
        }
        "render" => qed(&["render", &inside(args, "model")?]),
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
            "tools/list" => respond(&mut out, id, json!({"tools": tools()}))?,
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                let args = if params["arguments"].is_object() {
                    params["arguments"].clone()
                } else {
                    json!({})
                };
                let (text, is_error) = match call(name, &args) {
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
