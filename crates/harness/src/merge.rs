//! `qed merge` and `qed setup git` (roadmap steps 61b, 61e): two changes of
//! one model as one, by hand or as Git's merge driver.

use std::path::Path;
use std::process::Command;

use qed_core::merging;
use qed_core::report::Format;

use crate::{Rejected, Result, Workspace, or_refused, tools};

/// `qed merge BASE OURS THEIRS [--path MODEL.tuml] [--out MODEL.tuml]
/// [--take ELEMENT=SIDE]...
/// [--generated] [--format F] [--json]`. As Git's driver: exit status 0 when
/// merged, 1 when something is asked, with the result in OURS.
pub fn run([base, ours, theirs]: [&str; 3], args: &[&str]) -> Result<()> {
    let (mut path, mut out, mut generated) = (ours, None, false);
    let mut takes = Vec::new();
    let mut format = Format::Text;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--path" => path = it.next().ok_or("--path needs a file")?,
            "--out" => out = Some(*it.next().ok_or("--out needs a file")?),
            "--generated" => generated = true,
            "--take" => takes.push(*it.next().ok_or("--take needs a value")?),
            "--json" => format = Format::Json,
            "--format" => {
                let f = it.next().ok_or("--format needs a value")?;
                format = Format::parse(f).ok_or("--format is text, json or markdown")?;
            }
            other => return Err(format!("unexpected argument {other}").into()),
        }
    }
    if generated {
        return keep(path, ours, out);
    }
    let read = |f: &str| std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"));
    let texts = [read(base)?, read(ours)?, read(theirs)?];
    // Target models, transformations and texts that do not read are merged
    // by lines, as Git would.
    if !texts.iter().all(|t| t.trim_start().starts_with("Model ")) {
        return by_lines([base, ours, theirs], out);
    }
    let result = merging::merge(
        &Workspace::on_disk(),
        path,
        texts.each_ref().map(String::as_str),
        &merging::takes(takes)?,
        &tools(),
    );
    if result.is_err() && out.is_some() {
        // A driver leaves its best: the lines.
        let _ = by_lines([base, ours, theirs], out);
    }
    let mut merged = or_refused("merge", path, format, result)?;
    let text = merged.text.clone();
    match out {
        Some(file) => {
            std::fs::write(file, &text)?;
            merged.run.extra.remove("text");
            // To a driver's user, only what is asked or worth a look.
            let quiet = merged.found.diagnostics.is_empty() && format == Format::Text;
            if !quiet {
                eprintln!("qed: {path}");
                eprint!("{}", merged.render(format, &tools()));
            }
        }
        None if format == Format::Json => print!("{}", merged.render(format, &tools())),
        None => {
            print!("{text}");
            eprint!("{}", merged.render(format, &tools()));
        }
    }
    if merged.found.no_error() {
        Ok(())
    } else {
        Err(Rejected.into())
    }
}

/// A generated file is never merged: ours is kept, and how to make it again
/// is said.
fn keep(path: &str, ours: &str, out: Option<&str>) -> Result<()> {
    if let Some(out) = out.filter(|o| *o != ours) {
        std::fs::copy(ours, out)?;
    }
    let mut parts = Path::new(path)
        .iter()
        .filter_map(|p| p.to_str())
        .skip_while(|p| *p != "generated");
    let again = match (parts.next(), parts.next(), parts.next()) {
        (Some(_), Some("self"), _) => "qed gen self".to_string(),
        (Some(_), Some(profile), Some(service)) => {
            format!("qed gen {profile} --model MODEL (of {service})")
        }
        _ => "its generator".to_string(),
    };
    eprintln!(
        "qed: {path} is generated: not merged; when the models are, make it again with {again}"
    );
    Ok(())
}

fn by_lines([base, ours, theirs]: [&str; 3], out: Option<&str>) -> Result<()> {
    let done = Command::new("git")
        .args([
            "merge-file",
            "-p",
            "-L",
            "ours",
            "-L",
            "base",
            "-L",
            "theirs",
        ])
        .args([ours, base, theirs])
        .output()
        .map_err(|e| format!("cannot run git merge-file: {e}"))?;
    let status = done.status.code().unwrap_or(255);
    if status > 127 {
        return Err(String::from_utf8_lossy(&done.stderr).into_owned().into());
    }
    match out {
        Some(f) => std::fs::write(f, &done.stdout)?,
        None => print!("{}", String::from_utf8_lossy(&done.stdout)),
    }
    if status == 0 {
        Ok(())
    } else {
        Err(Rejected.into())
    }
}

/// The lines of `.gitattributes`, and the settings they need.
const ATTRIBUTES: [&str; 2] = ["*.tuml merge=qed", "generated/** merge=qed-generated"];
/// `program` is qed as the shell of Git's driver calls it.
fn settings(program: &str) -> [(&'static str, String); 4] {
    // Git takes a driver that cannot run for a conflict, and leaves ours in
    // the file without a mark: what theirs says would be lost unseen. So
    // without qed the lines are merged, as without this setup.
    let driver = |more: &str| {
        format!(
            "if command -v {program} >/dev/null 2>&1; then {program} merge %O %A %B --path %P --out %A{more}; else echo 'qed is not found: merged by lines' >&2; git merge-file -L ours -L base -L theirs %A %O %B; fi"
        )
    };
    [
        ("merge.qed.name", "models, by element".into()),
        ("merge.qed.driver", driver("")),
        (
            "merge.qed-generated.name",
            "generated files, made again".into(),
        ),
        ("merge.qed-generated.driver", driver(" --generated")),
    ]
}

/// qed by its name where `PATH` has it, else this very program.
fn program() -> Result<String> {
    let name = format!("qed{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    if std::env::split_paths(&path).any(|d| d.is_absolute() && d.join(&name).is_file()) {
        return Ok("qed".into());
    }
    let this = qed_core::name_of(&std::env::current_exe()?);
    // `%` begins what Git fills in.
    let quoted = this.replace('\'', r"'\''").replace('%', "%%");
    Ok(format!("'{quoted}'"))
}

fn git(args: &[&str]) -> Result<Option<String>> {
    let out = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(out.status.success().then_some(text))
}

/// `qed setup git [--check]`: the merge driver, in this repository only, and
/// only when asked.
pub fn setup(args: &[&str]) -> Result<()> {
    let check = match args {
        [] => false,
        ["--check"] => true,
        _ => return Err("usage: qed setup git [--check]".into()),
    };
    let top = git(&["rev-parse", "--show-toplevel"])?.ok_or("not in a Git repository")?;
    let file = Path::new(&top).join(".gitattributes");
    let mut text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut missing = Vec::new();
    for line in ATTRIBUTES {
        if !text.lines().any(|l| l.trim() == line) {
            missing.push(format!(".gitattributes: {line}"));
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text += line;
            text.push('\n');
        }
    }
    let attributes = !missing.is_empty();
    let program = program()?;
    for (name, value) in &settings(&program) {
        if git(&["config", "--local", "--get", name])?.as_ref() == Some(value) {
            continue;
        }
        missing.push(format!("{name} = {value}"));
        if !check && git(&["config", "--local", name, value])?.is_none() {
            return Err(format!("git config {name} failed").into());
        }
    }
    if check {
        if missing.is_empty() {
            println!("qed: Git merges models with qed here");
            return Ok(());
        }
        println!("qed: not set up; missing:");
        missing.iter().for_each(|m| println!("  {m}"));
        return Err(Rejected.into());
    }
    if attributes {
        std::fs::write(&file, text)?;
    }
    if missing.is_empty() {
        println!("qed: already set up");
    } else {
        println!("qed: Git now merges models with qed in this repository:");
        missing.iter().for_each(|m| println!("  {m}"));
        if program != "qed" {
            println!(
                "qed is not on PATH: Git calls this one, {program}. Run this again if it moves."
            );
        }
        println!(
            "Commit .gitattributes; the settings are this clone's own: each runs `qed setup git` once."
        );
    }
    Ok(())
}
