//! `qed cartridge-test (PROFILE | --profile-file PATH) --model MODEL
//! [--cartridge NAME] [--format text|json]` (step 50): what `qed
//! command-test` is for a program, for a cartridge written in qed and kept
//! outside it. Each part is read and checked, the cartridge runs twice on
//! the model as `qed gen` would run it, and what no part uses is told.

use qed_core::generating::Files;
use qed_core::outside::{self, Failure};
use qed_core::{Error, Workspace};
use serde_json::{Value, json};

use crate::command_test::{Asked, arguments, as_generated};
use crate::{Result, command, tools};

struct Tested {
    cartridge: String,
    files: usize,
    problems: Vec<Value>,
}

pub fn run(args: &[&str]) -> Result<()> {
    let Asked {
        profile: p,
        model,
        only,
        format,
    } = arguments("cartridge-test", args)?;
    let names: Vec<&String> = p
        .cartridges
        .iter()
        .filter(|c| p.outside.contains_key(*c) && only.is_none_or(|o| o == c.as_str()))
        .collect();
    if names.is_empty() {
        return Err(match only {
            Some(o) => format!("profile `{}` has no outside cartridge `{o}`", p.name),
            None => format!("profile `{}` has no outside cartridges", p.name),
        }
        .into());
    }
    let model = as_generated(model, &p)?;
    let mut tested = Vec::new();
    for name in names {
        let mut t = Tested {
            cartridge: name.clone(),
            files: 0,
            problems: Vec::new(),
        };
        // Read and run twice: nothing is kept from the first time.
        let once = || -> std::result::Result<(Files, Vec<Value>), Failure> {
            let ws = Workspace::on_disk();
            let loaded = outside::load(&ws, &p, name, &tools())?;
            let files = loaded.run(&outside::Input {
                model: &model,
                profile: &p,
            })?;
            let mut problems = loaded.warnings.clone();
            problems.extend(loaded.unused());
            Ok((files, problems))
        };
        match (once(), once()) {
            (Ok((first, problems)), Ok((second, _))) => {
                t.files = first.len();
                t.problems = problems;
                t.problems
                    .extend(command::differences(&first, &second).iter().map(|d| {
                        json!({"rule": "command.deterministic", "severity": "error", "message": d.message})
                    }));
            }
            (Err(e), _) | (_, Err(e)) => t.problems = failed(name, e)?,
        }
        tested.push(t);
    }
    let is_error = |p: &Value| p["severity"] == "error";
    let failed = tested.iter().any(|t| t.problems.iter().any(is_error));
    if format == "json" {
        let report: Vec<Value> = tested
            .iter()
            .map(|t| json!({"cartridge": t.cartridge, "files": t.files, "problems": t.problems}))
            .collect();
        print!(
            "{}",
            qed_model::canonical::to_string(&json!({
                "format": "qed.cartridge-test.v1",
                "passed": !failed,
                "cartridges": report,
            }))?
        );
    } else {
        for t in &tested {
            for p in &t.problems {
                println!(
                    "{}: {}[{}] {}",
                    t.cartridge,
                    p["severity"].as_str().unwrap_or("error"),
                    p["rule"].as_str().unwrap_or_default(),
                    outside::told(p)
                );
            }
            if !t.problems.iter().any(is_error) {
                println!(
                    "{}: every part passes its checks ({} files, two runs identical)",
                    t.cartridge, t.files
                );
            }
        }
    }
    if failed {
        Err("an outside cartridge does not pass".into())
    } else {
        Ok(())
    }
}

/// Why a cartridge made nothing, as problems.
fn failed(name: &str, e: Failure) -> Result<Vec<Value>> {
    Ok(match e {
        Failure::Refused(all) => all
            .into_iter()
            .map(|(element, reason)| {
                json!({
                    "rule": format!("Gen.{name}"),
                    "severity": "error",
                    "element": element,
                    "message": format!("refuses the model: {element}: {reason}"),
                })
            })
            .collect(),
        Failure::Failed(Error::Gate(e)) => return Err(e.into()),
        Failure::Failed(e) => outside::as_problems(&e),
    })
}
