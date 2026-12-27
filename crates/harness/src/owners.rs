//! `qed may`, `qed propose` and `qed approve`, and what `qed apply` and `qed
//! change` ask before they write (steps 61f, 63d): the texts of a project
//! are found here, and `qed_core::owning` decides.

use std::path::Path;

use qed_core::contract::Run;
use qed_core::owning::{self, Asked, FILE, Judged, Project};
use qed_core::report::Format;
use qed_core::{Workspace, applying};
use qed_model::ownership::Enforcement;

use crate::{Rejected, Result, or_refused, show, tools};

/// A change passes, and somebody has still to approve it; it is told.
#[derive(Debug)]
pub struct Unapproved;

impl std::fmt::Display for Unapproved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the change still needs an approval")
    }
}

impl std::error::Error for Unapproved {}

/// The exit status of a change that waits for an approval.
pub const AWAITING: u8 = 4;

/// Every `.tuml` file under a directory, by its path from there; links are
/// passed over. In the directory where somebody works (`work`), so are hidden
/// directories and those of builds, which hold copies of others. Two states
/// given as directories are read whole, so that nothing hides there.
fn texts(dir: &Path, work: bool) -> Result<Vec<(String, String)>> {
    fn walk(dir: &Path, name: &str, work: bool, out: &mut Vec<(String, String)>) -> Result<()> {
        let told = |e: std::io::Error| format!("{}: {e}", dir.display());
        for e in std::fs::read_dir(dir).map_err(told)? {
            let e = e.map_err(told)?;
            let (kind, file) = (e.file_type().map_err(told)?, e.file_name());
            // A name that is no text is no model's.
            let Some(file) = file.to_str() else { continue };
            let path = match name {
                "" => file.to_string(),
                dir => format!("{dir}/{file}"),
            };
            if kind.is_dir() {
                let copies = file.starts_with('.') || ["target", "node_modules"].contains(&file);
                if file != ".git" && !(work && copies) {
                    walk(&e.path(), &path, work, out)?;
                }
            } else if kind.is_file() && file.ends_with(".tuml") {
                let text = std::fs::read_to_string(e.path()).map_err(|e| format!("{path}: {e}"))?;
                out.push((path, text));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", work, &mut out)?;
    Ok(out)
}

/// A path from where qed runs, in one spelling: the policy is the policy
/// however it is called.
fn plain(path: &str) -> String {
    let here = std::env::current_dir().ok();
    let path = Path::new(path);
    let path = here
        .and_then(|h| path.strip_prefix(h).ok())
        .unwrap_or(path)
        .display()
        .to_string()
        .replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." if parts.last().is_some_and(|p| !["", ".."].contains(p)) => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// The project in a directory, with the policy at a path in it.
fn project(dir: &str, policy: &str, work: bool) -> Result<Project> {
    let policy = plain(policy);
    let mut texts = texts(Path::new(dir), work)?;
    let at = texts.iter().position(|(p, _)| *p == policy);
    let mut found = at.map(|i| texts.remove(i));
    if found.is_none() {
        // A policy may be where models are not looked for, but never behind a
        // link: what it leads to here is not what it leads to once merged.
        let mut path = Path::new(dir).to_path_buf();
        let mut linked = false;
        for part in Path::new(&policy).components() {
            path.push(part);
            linked |= path.is_symlink();
        }
        if !linked && path.is_file() {
            found = Some((policy, std::fs::read_to_string(path)?));
        }
    }
    Ok(Project::new(texts, found))
}

/// The project once a file of it has these texts: the policy too may be the
/// one that changes.
fn after(before: &Project, changed: &[(String, String)]) -> Project {
    let mut models: Vec<(String, String)> = Vec::new();
    let mut policy = before.policy.clone();
    for (path, text) in changed {
        let path = plain(path);
        match &mut policy {
            Some((p, t)) if *p == path => t.clone_from(text),
            _ => models.push((path, text.clone())),
        }
    }
    let mut after = before.with(&models);
    after.policy = policy;
    after
}

/// What the policy of the project where qed runs says of a change that is
/// about to be written; none: there is no policy, and nothing changes.
pub fn judge(changed: &[(String, String)], approvals: Option<&str>) -> Result<Option<Judged>> {
    let policy = match std::fs::read_to_string(FILE) {
        Ok(text) if owning::is_policy(&text) => text,
        _ if approvals.is_some() => {
            return Err(format!("--approvals: the project has no policy ({FILE})").into());
        }
        _ => return Ok(None),
    };
    let mut before = project(".", FILE, true)?;
    before.policy = Some((FILE.to_string(), policy));
    // A model outside the project is judged as one of it.
    let outside: Vec<(String, String)> = changed
        .iter()
        .map(|(p, _)| p)
        .filter(|p| Path::new(&plain(p)).is_absolute() || plain(p).starts_with(".."))
        .filter_map(|p| Some((plain(p), std::fs::read_to_string(p).ok()?)))
        .collect();
    let before = match outside.is_empty() {
        true => before,
        false => before.with(&outside),
    };
    let asked = match approvals {
        Some(file) => recorded(file)?,
        None => Asked::default(),
    };
    let after = after(&before, changed);
    Ok(Some(owning::decide(&before, &after, &asked, &tools())?))
}

/// Whether the policy wants a change refused that is not accepted.
pub fn refuses(j: &Judged) -> bool {
    let policy = j.policy.as_ref();
    !j.accepted() && policy.is_some_and(|p| p.enforcement() == Enforcement::Refuses)
}

fn recorded(file: &str) -> Result<Asked> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    Ok(owning::recorded(file, &text)?)
}

/// The arguments the three commands share.
#[derive(Default)]
struct Options<'a> {
    new: Option<&'a str>,
    patch: Option<&'a str>,
    policy: Option<&'a str>,
    by: Vec<&'a str>,
    approvals: Option<&'a str>,
    because: Option<&'a str>,
    reviews: Option<&'a str>,
    at: Option<&'a str>,
    format: Format,
}

fn options<'a>(command: &str, args: &[&'a str]) -> Result<Options<'a>> {
    let mut o = Options::default();
    let mut it = args.iter().copied();
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or(format!("{a} needs a value"));
        let judges = command == "may";
        match a {
            "--patch" => o.patch = Some(value()?),
            "--policy" => o.policy = Some(value()?),
            "--by" => o.by.push(value()?),
            "--approvals" => o.approvals = Some(value()?),
            "--because" if !judges => o.because = Some(value()?),
            "--reviews" if judges => o.reviews = Some(value()?),
            "--at" if judges => o.at = Some(value()?),
            "--format" if judges => {
                o.format = match value()? {
                    "text" => Format::Text,
                    "json" => Format::Json,
                    f => return Err(format!("unknown format {f:?}: use text or json").into()),
                }
            }
            f if f.starts_with("--") => return Err(format!("unknown option {f}").into()),
            f if o.new.is_none() => o.new = Some(f),
            f => return Err(format!("unexpected argument {f}").into()),
        }
    }
    if o.new.is_some() && o.patch.is_some() {
        return Err("give the new model or directory, or --patch PATCH, not both".into());
    }
    Ok(o)
}

/// Both states of the project; the second is none when only one is given.
fn states(old: &str, o: &Options<'_>) -> Result<(Project, Option<Project>)> {
    let policy = o.policy.unwrap_or(FILE);
    let read = |f: &str| std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"));
    if Path::new(old).is_dir() {
        if o.patch.is_some() {
            return Err("a patch changes one model: give the model, not a directory".into());
        }
        let new = o.new.map(|n| match Path::new(n).is_dir() {
            true => project(n, policy, false),
            false => Err(format!("{old} is a directory and {n} is not").into()),
        });
        return Ok((project(old, policy, o.new.is_none())?, new.transpose()?));
    }
    let before = project(".", policy, true)?;
    let path = plain(old);
    let is_policy = before.policy.as_ref().is_some_and(|(p, _)| *p == path);
    let mut before = match is_policy {
        true => before,
        false => before.with(&[(path.clone(), read(old)?)]),
    };
    let text = match (o.new, o.patch) {
        (Some(new), _) => {
            // The new state is no model of the project beside the old one.
            before = before.without(&plain(new));
            vec![(path, read(new)?)]
        }
        (None, Some(patch)) => {
            let mut notes = applying::Notes::default();
            let quiet = qed_core::Tools {
                gate: None,
                ..tools()
            };
            let text = read(patch)?;
            let options = applying::Options::default();
            let ws = Workspace::on_disk();
            let done = applying::apply(&ws, old, (patch, &text), options, &quiet, &mut notes)?;
            if done.texts.is_empty() {
                eprintln!("qed: the patch cannot be applied");
                show(&done.found, o.format, &done.run)?;
                return Err(Rejected.into());
            }
            done.texts
        }
        (None, None) => return Ok((before, None)),
    };
    let new = after(&before, &text);
    Ok((before, Some(new)))
}

/// `qed may OLD [NEW | --patch PATCH] …`.
pub fn may(old: &str, args: &[&str]) -> Result<()> {
    let o = options("may", args)?;
    let mut run = Run::new("may", old);
    let states = or_refused_boxed(states(old, &o), o.format, &run)?;
    let (before, Some(after)) = states else {
        let found = or_refused("may", old, o.format, owning::check(&states.0, &tools()))?;
        let found = qed_core::Found {
            asked: qed_core::Asked::Answered,
            ..found
        };
        if o.format == Format::Text && found.no_error() {
            for d in &found.diagnostics {
                println!("warning[{}] {}: {}", d.rule, d.element, d.message);
            }
            println!("qed: the policy holds on these models");
            return Ok(());
        }
        return show(&found, o.format, &run);
    };
    let mut asked = Asked {
        proposers: o.by.iter().map(ToString::to_string).collect(),
        ..Asked::default()
    };
    if let Some(file) = o.approvals {
        asked = asked.and(recorded(file)?);
    }
    match (o.reviews, o.at) {
        (Some(file), Some(at)) => {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            asked = asked.and(owning::reviewed(file, &text, at)?);
        }
        (None, None) => {}
        _ => return Err("--reviews and --at go together: whose reviews, of which commit".into()),
    }
    let judged = owning::decide(&before, &after, &asked, &tools());
    let judged = or_refused("may", old, o.format, judged)?;
    print!("{}", judged.render(&mut run, o.format, &tools())?);
    if judged.accepted() && judged.found.no_error() {
        Ok(())
    } else if judged.lacks() > 0 && judged.decision.is_some_and(|d| !d.lacks.is_empty()) {
        Err(Unapproved.into())
    } else {
        Err(Rejected.into())
    }
}

/// An error of the core told as the contract's object, as [`or_refused`].
fn or_refused_boxed<T>(result: Result<T>, format: Format, run: &Run) -> Result<T> {
    result.map_err(|e| match e.downcast::<qed_core::Error>() {
        Ok(e) => match or_refused::<T>(&run.command, &run.file, format, Err(*e)) {
            Err(e) => e,
            Ok(_) => unreachable!("it is an error"),
        },
        Err(e) => e,
    })
}

/// `qed propose` and `qed approve`: the record of a change.
pub fn record(command: &str, old: &str, args: &[&str]) -> Result<()> {
    let o = options(command, args)?;
    let file = o.approvals.ok_or("--approvals says which file to write")?;
    let [by] = o.by.as_slice() else {
        return Err("--by says who, once".into());
    };
    let (before, Some(after)) = states(old, &o)? else {
        return Err("give the new model or directory, or --patch PATCH".into());
    };
    let judged = owning::decide(&before, &after, &Asked::default(), &tools())?;
    let (Some(d), Some(policy)) = (&judged.decision, &judged.policy) else {
        return Err("the project has no policy: anybody may make this change".into());
    };
    let held = match std::fs::read_to_string(file) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{file}: {e}").into()),
    };
    let text = if command == "propose" {
        let at = (file, held.as_deref());
        let (text, dropped) = owning::propose(at, &d.change, by, o.because)?;
        if dropped > 0 {
            eprintln!("qed: {file} held {dropped} approval(s) of another change: dropped");
        }
        text
    } else {
        let held = held.ok_or(format!("{file} does not exist: `qed propose` writes it"))?;
        owning::approve((file, &held), &d.change, by, o.because, policy)?
    };
    std::fs::write(file, &text)?;
    let judged = owning::decide(&before, &after, &owning::recorded(file, &text)?, &tools())?;
    print!("{}", judged.text());
    Ok(())
}
