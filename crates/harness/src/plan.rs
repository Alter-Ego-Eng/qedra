//! `qed plan` (step 64a), and `qed apply` of a plan that was kept: the files
//! of the project are found and written here, and `qed_core::planning` says
//! what a change does.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use qed_core::planning::{self, Around, Planned, Target, To, summary};
use qed_core::{Error, Workspace, contract};
use qed_model::plan::{Plan, Ruling};
use serde_json::json;

use crate::{Format, Refused, Rejected, Result, load_profile, owners, tools};

/// The texts beside a file: the models it may use, and those that use it.
fn beside(file: &str, out: &mut BTreeMap<String, String>) -> Result<()> {
    let dir = Path::new(file).parent().unwrap_or(Path::new(""));
    let there = match dir.as_os_str().is_empty() {
        true => Path::new("."),
        false => dir,
    };
    let Ok(all) = std::fs::read_dir(there) else {
        return Ok(());
    };
    for e in all {
        let e = e?;
        if e.path().extension().is_some_and(|x| x == "tuml") && e.path().is_file() {
            let name = qed_core::name_of(&dir.join(e.file_name()));
            let text = std::fs::read_to_string(e.path()).map_err(|e| format!("{name}: {e}"))?;
            out.insert(name, text);
        }
    }
    Ok(())
}

/// The profiles named, or those whose files the project has.
fn targets(file: &str, named: &[&str]) -> Result<Vec<Target>> {
    let target = |name: &str, named| -> Result<Target> {
        let text = std::fs::read_to_string(format!("profiles/{name}.toml"))
            .map_err(|e| format!("profile {name:?}: {e}"))?;
        Ok(Target {
            called: name.to_string(),
            profile: load_profile(name)?,
            text,
            named,
        })
    };
    if !named.is_empty() {
        let mut all = Vec::new();
        for n in named.iter().collect::<BTreeSet<_>>() {
            all.push(target(n, true)?);
        }
        return Ok(all);
    }
    let mut names = Vec::new();
    for e in std::fs::read_dir("profiles").into_iter().flatten() {
        let path = e?.path();
        if path.extension().is_some_and(|x| x == "toml")
            && let Some(name) = path.file_stem().and_then(|n| n.to_str())
        {
            names.push(name.to_string());
        }
    }
    names.sort();
    let mut all = Vec::new();
    for n in names {
        let t = target(&n, false)?;
        let there = match &t.profile.output {
            Some(dir) => t.profile.models.iter().any(|m| m == file) && Path::new(dir).is_dir(),
            None => Path::new("generated").join(&t.profile.name).is_dir(),
        };
        if there {
            all.push(t);
        }
    }
    Ok(all)
}

/// The plan of a change of the model at `file`, on the project where qed
/// runs. `new` is where a new state was read from: no model of the project
/// beside the old one.
fn planned(
    file: &str,
    to: To<'_>,
    new: Option<&str>,
    fix: bool,
    targets: &[Target],
) -> Result<Planned> {
    let mut texts = BTreeMap::new();
    beside(file, &mut texts)?;
    for t in targets {
        for m in &t.profile.models {
            beside(m, &mut texts)?;
        }
    }
    if let Some(new) = new {
        texts.remove(new);
    }
    let holds = |path: &str| std::fs::read(path).ok();
    let judge = |texts: &[(String, String)]| {
        owners::judge(texts, None).map_err(|e| match e.downcast::<Error>() {
            Ok(e) => *e,
            Err(e) => Error::Misuse(format!("the policy of this project: {e}")),
        })
    };
    let around = Around {
        holds: &holds,
        judge: &judge,
    };
    let ws = Workspace::new(texts);
    Ok(planning::plan(
        &ws,
        file,
        to,
        fix,
        targets,
        &around,
        &tools(),
    )?)
}

fn read(file: &str) -> Result<String> {
    Ok(std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?)
}

/// `qed plan MODEL (PATCH... | NEW.tuml) [--profile P]... [--fix] [--format
/// text|markdown|json] [--out FILE]`.
pub fn run(file: &str, args: &[&str]) -> Result<()> {
    let (mut given, mut profiles, mut fix) = (Vec::new(), Vec::new(), false);
    let (mut format, mut out) = (Format::Text, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--profile" => profiles.push(*it.next().ok_or("--profile needs a name")?),
            "--fix" => fix = true,
            "--json" => format = Format::Json,
            "--format" => {
                let f = it.next().ok_or("--format needs a value")?;
                format = Format::parse(f)
                    .ok_or(format!("unknown format {f:?}: use text, markdown or json"))?;
            }
            "--out" => out = Some(*it.next().ok_or("--out needs a file")?),
            f if f.starts_with("--") => return Err(format!("unknown option {f}").into()),
            f => given.push(f),
        }
    }
    if !file.ends_with(".tuml") {
        return Err(format!("{file}: a plan is of a model, a .tuml file").into());
    }
    let file = qed_core::name_of(Path::new(file.strip_prefix("./").unwrap_or(file)));
    let mut texts = Vec::new();
    for f in &given {
        texts.push(((*f).to_string(), read(f)?));
    }
    let state = given.iter().any(|f| f.ends_with(".tuml"));
    // A new state elsewhere is with the models beside it; there they are.
    let folder = |f: &str| {
        f.rsplit_once('/')
            .map_or(String::new(), |(d, _)| format!("{d}/"))
    };
    let mut new_beside = Vec::new();
    if let [new] = given.as_slice()
        && state
        && folder(new) != folder(&file)
    {
        let mut there = BTreeMap::new();
        beside(new, &mut there)?;
        for (name, text) in there {
            let name = name.rsplit('/').next().unwrap_or_default().to_string();
            new_beside.push((folder(&file) + &name, text));
        }
    }
    let to = match texts.as_slice() {
        [] => return Err("give the patches, or the new state of the model".into()),
        [(_, text)] if state => To::State(text, &new_beside),
        _ if state => return Err("give patches, or one new state of the model".into()),
        all => To::Patches(all),
    };
    let new = state.then(|| given[0].strip_prefix("./").unwrap_or(given[0]));
    let made = planned(&file, to, new, fix, &targets(&file, &profiles)?)?;
    for c in &made.corrections {
        eprintln!("qed: corrected the patch, line {}: {}", c.line, c.title);
    }
    match format {
        Format::Text => print!("{}", summary::report(&made.plan)?),
        Format::Markdown => print!("{}", summary::markdown(&made.plan)?),
        Format::Json => print!("{}", made.json()?),
    }
    if let Some(out) = out {
        std::fs::write(out, planning::kept(&made.plan)?)?;
        eprintln!("qed: the plan is kept in {out}: `qed apply {out}` does what it says");
    }
    verdict(&made.plan)
}

/// The exit status of a plan: as `qed apply` of the change would end.
fn verdict(plan: &Plan) -> Result<()> {
    let wrong = |all: &[qed_model::plan::Obstacle]| {
        all.iter()
            .any(|o| o.problem.severity == qed_model::library::Severity::Error)
    };
    if plan.ruling == Ruling::Declined {
        return Err(Refused.into());
    }
    if plan.ruling != Ruling::Accepted || wrong(&plan.problems) {
        return Err(Rejected.into());
    }
    match &plan.decision {
        Some(d) if !d.lacks.is_empty() => Err(owners::Unapproved.into()),
        _ if wrong(&plan.policy_problems) => Err(Rejected.into()),
        _ => Ok(()),
    }
}

/// Whether a file is a plan that was kept.
pub fn is_kept(file: &str) -> bool {
    std::fs::read_to_string(file).is_ok_and(|t| planning::is_plan(&t))
}

/// `qed apply PLAN [--approvals FILE] [--dry-run] [--format text|json]`: what
/// the plan says, or nothing. Nothing in the file is believed: the plan is made
/// again from the patches it holds, on the project as it is, and has to
/// come out the same.
pub fn apply(file: &str, args: &[&str]) -> Result<()> {
    let (mut approvals, mut dry_run, mut format) = (None, false, Format::Text);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--approvals" => approvals = Some(*it.next().ok_or("--approvals needs a file")?),
            "--dry-run" => dry_run = true,
            "--json" => format = Format::Json,
            "--format" => match it.next() {
                Some(&"text") => format = Format::Text,
                Some(&"json") => format = Format::Json,
                _ => return Err("--format of a plan needs text or json".into()),
            },
            f => return Err(format!("{f}: not with a plan").into()),
        }
    }
    let kept = planning::read(file, &read(file)?)?;
    within(&kept)?;
    let profiles: Vec<&str> = (kept.origin.profiles.iter())
        .map(|s| s.name.as_str())
        .collect();
    let targets = match profiles.as_slice() {
        [] => Vec::new(),
        all => targets(&kept.file, all)?,
    };
    let patches: Vec<(String, String)> = (kept.patches.iter())
        .map(|p| (p.name.clone(), p.text.clone()))
        .collect();
    let to = match &kept.state {
        Some(text) => To::State(text, &[]),
        None => To::Patches(&patches),
    };
    let now = planned(&kept.file, to, None, false, &targets)?;
    let since = planning::since(&kept, &now.plan);
    let end = |applied: bool, why: &[String], judged: Option<&qed_core::owning::Judged>| {
        if format == Format::Json {
            let mut run = contract::Run::new("apply", &kept.file);
            run.set("applied", json!(applied));
            if let Some(j) = judged {
                run.set("accepted", json!(j.accepted()));
                run.set("decision", j.json()?);
            }
            let problem = |w: &String| json!({"rule": "Read", "message": w});
            print!("{}", run.render(why.iter().map(problem).collect()));
        }
        Ok::<(), Box<dyn std::error::Error>>(())
    };
    if !since.is_empty() {
        eprintln!("qed: nothing is written: this is no longer what the plan says");
        for w in &since {
            eprintln!("qed: {w}");
        }
        eprintln!("qed: plan the change again");
        end(false, &since, None)?;
        return Err(Rejected.into());
    }
    if now.writes.is_empty() || !matches!(now.plan.ruling, Ruling::Accepted) {
        eprint!("{}", summary::text(&now.plan)?);
        eprintln!("qed: nothing is written");
        let why = match now.plan.ruling {
            Ruling::Accepted => Vec::new(),
            _ => vec!["the plan is of a change that is refused".to_string()],
        };
        end(false, &why, None)?;
        return match now.plan.ruling {
            Ruling::Accepted => Ok(()),
            Ruling::Declined => Err(Refused.into()),
            _ => Err(Rejected.into()),
        };
    }
    // Whether it may be made, with the approvals given since.
    let models: Vec<(String, String)> = (now.writes.iter())
        .filter(|(p, _)| now.plan.models.iter().any(|m| m.path == *p))
        .filter_map(|(p, b)| Some((p.clone(), String::from_utf8(b.clone()?).ok()?)))
        .collect();
    let judged = owners::judge(&models, approvals)?.filter(|j| j.decision.is_some());
    if let Some(j) = &judged
        && !j.accepted()
    {
        for l in j.text().lines() {
            eprintln!("qed: policy: {l}");
        }
        if owners::refuses(j) && !dry_run {
            eprintln!("qed: nothing is written: the policy refuses a change that is not accepted");
            end(
                false,
                &["the change still needs an approval".into()],
                Some(j),
            )?;
            return Err(owners::Unapproved.into());
        }
    }
    for (path, bytes) in &now.writes {
        let done = match (bytes, dry_run) {
            (Some(bytes), false) => {
                if let Some(dir) = Path::new(path).parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(path, bytes).map_err(|e| format!("{path}: {e}"))?;
                "wrote"
            }
            (None, false) => {
                std::fs::remove_file(path).map_err(|e| format!("{path}: {e}"))?;
                "removed"
            }
            (Some(_), true) => "would write",
            (None, true) => "would remove",
        };
        if format == Format::Text {
            println!("{done} {path}");
        }
    }
    end(!dry_run, &[], judged.as_ref())
}

/// A plan comes from outside: it names a model of this project, and profiles
/// by their names.
fn within(plan: &Plan) -> Result<()> {
    let path = Path::new(&plan.file);
    let inside =
        !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_)));
    if !inside || !plan.file.ends_with(".tuml") {
        return Err(format!(
            "{:?}: a plan is applied to a model of this project",
            plan.file
        )
        .into());
    }
    let named = |n: &str| {
        !n.is_empty()
            && n.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    match plan.origin.profiles.iter().find(|s| !named(&s.name)) {
        Some(s) => Err(format!("{:?} is no name of a profile", s.name).into()),
        None => Ok(()),
    }
}
