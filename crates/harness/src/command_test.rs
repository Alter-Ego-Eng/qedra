//! `qed command-test (PROFILE | --profile-file PATH) --model MODEL
//! [--cartridge NAME] [--format text|json]` (step 50): the conformance test
//! of command cartridges. It runs each command of the profile on the model
//! as `qed gen` would, twice whatever `rerun` says, and reports every rule
//! of `qed.command.v1` the program breaks, each with its rule and where:
//! the pin, the run, the output schema, the paths, refusals that name no
//! element of the model, and files that differ between the two runs.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::command::{self, Problem};
use crate::{Result, gate_checked, load_profile, load_profile_file, lower_checked};

/// What a command's test found.
struct Tested {
    cartridge: String,
    files: usize,
    problems: Vec<Problem>,
}

/// What a conformance test is asked for.
pub struct Asked<'a> {
    pub profile: qed_mda::Profile,
    pub model: &'a str,
    /// One cartridge only.
    pub only: Option<&'a str>,
    pub format: &'a str,
}

/// The arguments of `qed command-test` and of `qed cartridge-test`.
pub fn arguments<'a>(command: &str, args: &[&'a str]) -> Result<Asked<'a>> {
    let usage = format!(
        "qed {command} (PROFILE | --profile-file PATH) --model MODEL [--cartridge NAME] [--format text|json]"
    );
    let (mut profile, mut model, mut only, mut format) = (None, None, None, "text");
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .copied()
                .ok_or(format!("{arg} needs a value; {usage}"))
        };
        match *arg {
            "--profile-file" => profile = Some(load_profile_file(value()?)?),
            "--model" => model = Some(value()?),
            "--cartridge" => only = Some(value()?),
            "--format" => format = value()?,
            name if !name.starts_with('-') && profile.is_none() => {
                profile = Some(load_profile(name)?)
            }
            other => return Err(format!("unexpected argument {other:?}; {usage}").into()),
        }
    }
    let (Some(profile), Some(model)) = (profile, model) else {
        return Err(usage.into());
    };
    if !["text", "json"].contains(&format) {
        return Err(format!("unknown format {format:?}: use text or json").into());
    }
    if profile.output.is_some() {
        return Err(format!("profile `{}` generates from its own models", profile.name).into());
    }
    Ok(Asked {
        profile,
        model,
        only,
        format,
    })
}

/// The model as `qed gen` gives it to what is outside qed.
pub fn as_generated(model: &str, p: &qed_mda::Profile) -> Result<qed_model::ir::Model> {
    let model = match p.deployment {
        None => gate_checked(model)?,
        Some(_) => lower_checked(model, p)?.0,
    };
    Ok(qed_model::lowering::lower(
        &qed_model::tuml::workspace::compose(&model, &[]),
    ))
}

pub fn run(args: &[&str]) -> Result<()> {
    let Asked {
        profile: p,
        model: model_path,
        only,
        format,
    } = arguments("command-test", args)?;
    let names: Vec<&String> = p
        .cartridges
        .iter()
        .filter(|c| p.commands.contains_key(*c) && only.is_none_or(|o| o == c.as_str()))
        .collect();
    if names.is_empty() {
        return Err(match only {
            Some(o) => format!("profile `{}` has no command `{o}`", p.name),
            None => format!("profile `{}` has no command cartridges", p.name),
        }
        .into());
    }
    let model = as_generated(model_path, &p)?;
    let mut known = BTreeSet::new();
    command::element_names(&serde_json::to_value(&model)?, &mut known);
    let mut tested = Vec::new();
    for name in names {
        let c = &p.commands[name];
        let input = command::input(name, &model, &p)?;
        let mut t = Tested {
            cartridge: name.clone(),
            files: 0,
            problems: Vec::new(),
        };
        let runs = command::prepare(c, &p).and_then(|program| {
            let first = command::launch(&program, c, &input)?;
            let second = command::launch(&program, c, &input)?;
            Ok((first, second))
        });
        match runs {
            Err(problem) => t.problems.push(problem),
            Ok((first, second)) => {
                let first = command::output(&first);
                t.files = first.files.len();
                t.problems.extend(first.problems.iter().cloned());
                for (i, (element, reason)) in first.refusals.iter().enumerate() {
                    let at = format!("refusals[{i}]");
                    if !known.contains(element) {
                        t.problems.push(problem(
                            "command.refusal-element",
                            &format!("{at}.element"),
                            format!("the refusal names \"{element}\", which is no name or id of the model; name the element refused, so the refusal shows where it is"),
                        ));
                    }
                    t.problems.push(problem(
                        "command.refusal",
                        &at,
                        format!("refuses the model: {element}: {reason}"),
                    ));
                }
                let second = command::output(&second);
                if first.problems.is_empty() && second.problems.is_empty() {
                    t.problems
                        .extend(command::differences(&first.files, &second.files));
                } else if first.problems != second.problems {
                    t.problems.push(problem(
                        "command.deterministic",
                        "",
                        "the program is not deterministic: two runs on the same input break different rules"
                            .into(),
                    ));
                }
            }
        }
        tested.push(t);
    }
    let failed = tested.iter().any(|t| t.problems.iter().any(|p| !p.warning));
    if format == "json" {
        let report: Vec<Value> = tested
            .iter()
            .map(|t| {
                json!({
                    "cartridge": t.cartridge,
                    "files": t.files,
                    "problems": t.problems.iter().map(|p| json!({
                        "rule": p.rule,
                        "at": p.at,
                        "message": p.message,
                        "severity": if p.warning { "warning" } else { "error" },
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        print!(
            "{}",
            qed_model::canonical::to_string(&json!({
                "format": "qed.command-test.v1",
                "passed": !failed,
                "commands": report,
            }))?
        );
    } else {
        for t in &tested {
            for p in &t.problems {
                let level = if p.warning { "warning" } else { "error" };
                let at = if p.at.is_empty() {
                    String::new()
                } else {
                    format!(" {}", p.at)
                };
                println!("{}: {level}[{}]{at}: {}", t.cartridge, p.rule, p.message);
            }
            if t.problems.iter().all(|p| p.warning) {
                println!(
                    "{}: conforms to {} ({} files, two runs identical)",
                    t.cartridge,
                    command::FORMAT,
                    t.files
                );
            }
        }
    }
    if failed {
        Err("a command cartridge does not conform".into())
    } else {
        Ok(())
    }
}

fn problem(rule: &'static str, at: &str, message: String) -> Problem {
    Problem {
        rule,
        at: at.into(),
        message,
        warning: false,
    }
}
