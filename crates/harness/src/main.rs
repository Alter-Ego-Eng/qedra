//! `qed`: the harness command line.

use std::process::ExitCode;

mod agents;
mod agree;
mod architecture;
mod ask;
mod cartridge_test;
mod change;
mod command;
mod command_test;
mod commands;
mod conform;
mod data;
mod evaluate;
mod impact;
mod inquire;
mod lift;
mod lsp;
mod mcp;
mod merge;
mod openapi;
mod owners;
mod plan;
mod roundtrip;
mod tokens;
mod trace;
mod transform;
mod translate;

use qed_core::contract::Run;
use qed_core::report::{self, Format, Sources};
use qed_core::{Found, Question, Workspace, generating, reading};
use qed_model::{
    canonical,
    ir::{Diagnostic, Model},
    tuml,
};

mod reference;
use reference::*;

mod patching;
use patching::*;

mod checking;
use checking::*;

mod tools;
use tools::*;

/// The stack of the command: more than the deepest sentence that is read
/// takes (`tuml::NESTING`). Only what is used of it takes memory.
const STACK: usize = 256 << 20;

fn main() -> ExitCode {
    let command = std::thread::Builder::new()
        .name("main".into())
        .stack_size(STACK)
        .spawn(command_line);
    match command.map(std::thread::JoinHandle::join) {
        Ok(Ok(code)) => code,
        // A panic, already told.
        Ok(Err(_)) => ExitCode::from(101),
        Err(e) => {
            eprintln!("qed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn command_line() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["parse", file] => parse(file, Format::Text),
        ["parse", file, "--json"] | ["parse", file, "--format", "json"] => {
            parse(file, Format::Json)
        }
        ["fmt", "--check", "--canonical", files @ ..]
        | ["fmt", "--canonical", "--check", files @ ..]
            if !files.is_empty() =>
        {
            fmt(files, true, true)
        }
        ["fmt", "--canonical", files @ ..] if !files.is_empty() => fmt(files, false, true),
        ["fmt", "--check", files @ ..] if !files.is_empty() => fmt(files, true, false),
        ["fmt", files @ ..] if !files.is_empty() => fmt(files, false, false),
        ["ir", "fmt", file] => ir_fmt(file),
        ["ir", "check-fmt", files @ ..] if !files.is_empty() => ir_check_fmt(files),
        ["ir", "compact", file] => ir_compact(file),
        ["ir", "expand", file] => ir_expand(file),
        ["ir", "lower", file] => ir_lower(file),
        ["gen", "--profile-file", path, rest @ ..] => load_profile_file(path)
            .and_then(|p| gen_command(&p, &format!("--profile-file {path}"), rest)),
        ["gen", profile, rest @ ..] => {
            load_profile(profile).and_then(|p| gen_command(&p, profile, rest))
        }
        ["command-test", rest @ ..] => command_test::run(rest),
        ["apply", file, rest @ ..]
            if rest.first().is_none_or(|a| a.starts_with("--")) && plan::is_kept(file) =>
        {
            plan::apply(file, rest)
        }
        ["plan", model, rest @ ..] => plan::run(model, rest),
        ["cartridge-test", rest @ ..] => cartridge_test::run(rest),
        ["read", file, rest @ ..] => data::read(file, rest),
        ["edit", file, rest @ ..] => data::edit(file, rest),
        ["apply", model, patch, rest @ ..] => match patches_and_flags(rest) {
            Some(([], f)) => apply(model, patch, f),
            Some((more, f)) => apply_several(model, &[&[*patch], more].concat(), &f),
            None => {
                eprint!("{}", commands::usage());
                return ExitCode::from(2);
            }
        },
        ["patch", file, rest @ ..] => show_patch(file, rest),
        ["merge", base, ours, theirs, rest @ ..] => merge::run([base, ours, theirs], rest),
        ["setup", "git", rest @ ..] => merge::setup(rest),
        ["rebase", model, patch, rest @ ..] => rebase(model, patch, rest),
        ["may", old, rest @ ..] => owners::may(old, rest),
        ["propose", old, rest @ ..] => owners::record("propose", old, rest),
        ["approve", old, rest @ ..] => owners::record("approve", old, rest),
        ["change", model, rest @ ..] => change::run(model, rest),
        ["fix", model, rest @ ..] => fix(model, rest),
        ["lsp"] => lsp::run(),
        ["mcp"] => mcp::run(),
        ["guard"] => agents::guard(),
        ["agent-files", rest @ ..] => agents::agent_files(rest),
        ["--help" | "-h" | "help"] => {
            print!("{}", commands::usage());
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("qed {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["language", rest @ ..] => language(rest),
        ["rules", rest @ ..] => rules(rest),
        ["commands", rest @ ..] => commands::run(rest),
        ["architecture", rest @ ..] => architecture::run(rest),
        ["render", file] => render_page(file),
        ["lower", file, "--profile", profile] => lower(file, profile, "json"),
        ["lower", file, "--profile", profile, "--format", format] => lower(file, profile, format),
        ["diff", old, rest @ ..] => diff_command(old, rest),
        ["trace", model, places @ ..] => trace::run(model, places).map_err(Into::into),
        ["lift", "--tokens", rest @ ..] => tokens::run(rest),
        ["lift", "--openapi", rest @ ..] => openapi::run(rest),
        ["lift", dir, rest @ ..] if rest.contains(&"--model") => roundtrip::run(dir, rest),
        ["agree", rest @ ..] => agree::run(rest),
        ["conform", dir, rest @ ..] => conform::run(dir, rest),
        ["translate", source, rest @ ..] => translate::run(source, rest),
        ["transform", file, rest @ ..] => transform::run(file, rest),
        ["export", "--ocl", file] => export_ocl(file),
        ["export", "--alf", file] => transform::export_alf(file),
        ["import", "--ocl", ocl, "--model", model, rest @ ..] => import_ocl(ocl, model, rest),
        ["lift", dir, rest @ ..] => lift::run(dir, rest).map_err(|e| e.to_string().into()),
        ["grammar", start, flags @ ..] => grammar(start, flags),
        ["view", file, "--target", target] => view(file, target, false, false),
        ["view", file, "--target", target, "--procedures"] => view(file, target, true, false),
        [
            "view",
            file,
            "--target",
            target,
            "--procedures",
            "--transformed",
        ] => view(file, target, true, true),
        ["evaluate", model, facts, rest @ ..] => evaluate::run(model, facts, rest),
        ["ask-for", model, facts, rest @ ..] => inquire::ask_for(model, facts, rest),
        ["read-answer", model, value, answer, rest @ ..] => {
            inquire::read_answer(model, value, answer, rest)
        }
        ["ask", file, rest @ ..] => ask::run(file, rest),
        ["context", file] => context(file, "full"),
        ["context", file, "--detail", level] => context(file, level),
        ["check", file, flags @ ..] => match parse_flags(flags) {
            Some(Flags {
                dry_run: false,
                fix: false,
                review: None,
                format,
                profiles,
                base: None,
                record: false,
                approvals: None,
            }) => check(file, format, &profiles),
            _ => {
                eprint!("{}", commands::usage());
                return ExitCode::from(2);
            }
        },
        ["schema"] => canonical::ir_schema()
            .map(|s| print!("{s}"))
            .map_err(Into::into),
        ["schema", "--platform"] => canonical::platform_schema()
            .map(|s| print!("{s}"))
            .map_err(Into::into),
        ["schema", "--target"] => canonical::target_schema()
            .map(|s| print!("{s}"))
            .map_err(Into::into),
        ["schema", "--view"] => canonical::view_schema()
            .map(|s| print!("{s}"))
            .map_err(Into::into),
        ["schema", "--dir", dir] => schema_dir(dir, false),
        ["schema", "--dir", dir, "--check"] => schema_dir(dir, true),
        ["profile", name] => load_profile(name).and_then(|p| {
            print!("{}", canonical::to_string(&p.to_model())?);
            Ok(())
        }),
        ["cartridges"] => {
            for c in qed_codegen::registry() {
                println!("{}\t{}\t{}", c.id(), c.version(), c.profiles().join(","));
            }
            Ok(())
        }
        _ => {
            eprint!("{}", commands::usage());
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.is::<Rejected>() => ExitCode::FAILURE,
        Err(e) if e.is::<Refused>() => ExitCode::from(REFUSED),
        Err(e) if e.is::<owners::Unapproved>() => ExitCode::from(owners::AWAITING),
        Err(e) => {
            eprintln!("qed: {e}");
            ExitCode::FAILURE
        }
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn ir_fmt(file: &str) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    std::fs::write(file, reading::canonical_ir(file, &text)?)?;
    Ok(())
}

fn ir_check_fmt(files: &[&str]) -> Result<()> {
    let mut bad = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(file)?;
        if reading::canonical_ir(file, &text)? != text {
            bad.push(*file);
        }
    }
    if bad.is_empty() {
        Ok(())
    } else {
        Err(format!("not canonical: {}", bad.join(", ")).into())
    }
}

fn ir_compact(file: &str) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    let value = if file.ends_with(".psm.json") {
        serde_json::to_value(canonical::from_str::<qed_model::psm::Platform>(&text)?)?
    } else if file.ends_with(".target.json") {
        serde_json::to_value(canonical::from_str::<qed_model::target::Target>(&text)?)?
    } else if file.ends_with(".view.json") {
        serde_json::to_value(canonical::from_str::<qed_model::bounded::View>(&text)?)?
    } else if file.ends_with(".language.json") {
        serde_json::to_value(canonical::from_str::<qed_model::language::Language>(&text)?)?
    } else {
        serde_json::to_value(canonical::from_str::<Model>(&text)?)?
    };
    println!("{}", serde_json::to_string(&value)?);
    Ok(())
}

/// `qed ir lower FILE`: the lowered model, as canonical JSON.
fn ir_lower(file: &str) -> Result<()> {
    let model = reading::lower(&Workspace::on_disk(), file)?;
    print!("{}", canonical::to_string(&model)?);
    Ok(())
}

/// The model with nested machines made flat, and derived values and calls
/// expanded, compactly: what
/// `qed-check --expand` gives (the IR agreement script compares them).
fn ir_expand(file: &str) -> Result<()> {
    let model = canonical::from_str::<Model>(&std::fs::read_to_string(file)?)?;
    let model = qed_model::derived::expand(&qed_model::nested::flatten(&model));
    let model = qed_model::units::expand(&qed_model::invoke::expand(&model));
    println!("{}", serde_json::to_string(&serde_json::to_value(&model)?)?);
    Ok(())
}

/// `qed parse FILE`: the canonical IR; with `--format json`, the contract's
/// object, every problem reading the text included. The gate is not run.
fn parse(file: &str, format: Format) -> Result<()> {
    let ws = Workspace::on_disk();
    if format == Format::Text {
        let content = reading::read(&ws, file)?;
        print!("{}", content.canonical()?);
        return Ok(());
    }
    let parsed = or_refused("parse", file, format, reading::parse(&ws, file))?;
    show(&parsed.found, format, &parsed.run)
}

/// `qed fmt`: the canonical layout, keeping accepted phrases as written;
/// `--canonical`: the canonical phrases too (step 29d).
fn fmt(files: &[&str], check: bool, canonical: bool) -> Result<()> {
    let mut bad = Vec::new();
    for file in files {
        let printed = reading::format(&Workspace::on_disk(), file, canonical, &tools())?;
        if printed != std::fs::read_to_string(file)? {
            if check {
                bad.push(*file);
            } else {
                std::fs::write(file, printed)?;
            }
        }
    }
    if bad.is_empty() {
        Ok(())
    } else {
        let what = if canonical {
            "not in canonical form"
        } else {
            "not formatted (run qed fmt)"
        };
        Err(format!("{what}: {}", bad.join(", ")).into())
    }
}

/// Generate artifacts. A self-hosting profile generates from its own
/// metamodels into its `output`; a deployment profile lowers `model` and writes
/// each cartridge's files to `generated/<profile>/<service>/<cartridge>/`.
/// `qed gen PROFILE [--model MODEL] [--out DIR] [--check]`.
fn gen_command(p: &qed_mda::Profile, profile: &str, args: &[&str]) -> Result<()> {
    let (mut model, mut out, mut check) = (None, None, false);
    let mut i = 0;
    while i < args.len() {
        match (args[i], args.get(i + 1)) {
            ("--model", Some(m)) => {
                model = Some(*m);
                i += 1;
            }
            ("--out", Some(d)) => {
                out = Some(*d);
                i += 1;
            }
            ("--check", _) => check = true,
            (other, _) => return Err(format!("qed gen: unexpected argument {other:?}").into()),
        }
        i += 1;
    }
    generate(p, profile, model, out, check)
}

/// `profile` is how the command line named the profile, for messages.
fn generate(
    p: &qed_mda::Profile,
    profile: &str,
    model: Option<&str>,
    out: Option<&str>,
    check: bool,
) -> Result<()> {
    command::CHECKING.store(check, std::sync::atomic::Ordering::Relaxed);
    if p.output.is_some() && (model.is_some() || out.is_some()) {
        return Err(format!("profile `{profile}` generates from its own models").into());
    }
    if p.output.is_none() && model.is_none() {
        return Err(match p.deployment {
            None => format!("profile `{profile}` generates from a domain model: add --model FILE"),
            Some(_) => format!("profile `{profile}` lowers a domain model: add --model FILE"),
        }
        .into());
    }
    let made = generating::generate(&Workspace::on_disk(), p, model, &tools())?;
    explain(made.refused, &made.found, &made.run, p)?;
    // Which texts have no maximum, on a target that takes them; the code is
    // generated all the same.
    for d in &made.warnings {
        eprintln!("qed: warning[{}] {}: {}", d.rule, d.element, d.message);
    }
    let base = match (&p.output, out) {
        (Some(dir), _) => std::path::PathBuf::from(dir),
        (None, Some(dir)) => std::path::PathBuf::from(dir),
        (None, None) => std::path::Path::new("generated")
            .join(&p.name)
            .join(&made.service),
    };
    // A generator that refuses leaves nothing half written.
    if let Some(e) = made.failed {
        return Err(e.into());
    }
    let mut stale = Vec::new();
    for (id, files) in &made.files {
        let base = match p.output {
            Some(_) => base.clone(),
            None => base.join(id),
        };
        sync_files(files, &base, check, &mut stale)?;
    }
    if stale.is_empty() {
        Ok(())
    } else {
        let again = match model {
            Some(m) => format!("qed gen {profile} --model {m}"),
            None => format!("qed gen {profile}"),
        };
        Err(format!("not up to date (run `{again}`): {}", stale.join(", ")).into())
    }
}

/// The files one cartridge generates from a model.
fn run_cartridge(
    id: &str,
    model: &Model,
    used: &[Model],
    p: &qed_mda::Profile,
    platform: Option<&qed_model::psm::Platform>,
) -> Result<command::Files> {
    let sources = Sources::default();
    Ok(generating::cartridge(
        &Workspace::on_disk(),
        id,
        model,
        used,
        p,
        platform,
        &sources,
        &tools(),
    )?)
}

/// Write files under `base`, or with `check`, record those that differ.
fn sync_files(
    files: &command::Files,
    base: &std::path::Path,
    check: bool,
    stale: &mut Vec<String>,
) -> Result<()> {
    for (rel, contents) in files {
        let target = base.join(rel);
        let same = std::fs::read(&target).is_ok_and(|old| old == *contents);
        if same {
            continue;
        }
        if check {
            stale.push(target.display().to_string());
        } else {
            if let Some(dir) = target.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&target, contents)?;
            println!("wrote {}", target.display());
        }
    }
    Ok(())
}

/// The gate rejected the model; diagnostics are already printed.
#[derive(Debug)]
struct Rejected;

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("model rejected by the gate")
    }
}

impl std::error::Error for Rejected {}

/// The exit status when the answer to a request is that it cannot be done
/// (step 63b): neither a success nor a failure of qed or of a patch.
const REFUSED: u8 = 3;

/// The answer is a refusal; it is already printed.
#[derive(Debug)]
struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the answer is that this cannot be done")
    }
}

impl std::error::Error for Refused {}

fn load_model(file: &str) -> Result<Model> {
    Ok(Workspace::on_disk().model(file)?)
}

/// Apply a patch, then run the gate; write the canonical model only if both succeed.
/// Options of `check` and `apply`, in any order: `--dry-run`, `--review FILE`,
/// `--json` (the same as `--format json`), `--format text|json|markdown`.
struct Flags<'a> {
    dry_run: bool,
    /// `apply --fix`: correct what has one plausible correction first.
    fix: bool,
    /// `check --profile P` and `--profile-file PATH` (repeatable): also
    /// what the profile's lowering, platform gate and cartridges refuse.
    profiles: Vec<Chosen<'a>>,
    review: Option<&'a str>,
    format: Format,
    /// `apply --base FILE`: the model as the patch's author had read it.
    base: Option<&'a str>,
    /// `apply --record`: write into the patch what it was written against.
    record: bool,
    /// `apply --approvals FILE`: who proposed and approved the change.
    approvals: Option<&'a str>,
}

/// The other patches of `apply`, and its flags.
fn patches_and_flags<'a, 'b>(args: &'b [&'a str]) -> Option<(&'b [&'a str], Flags<'a>)> {
    let n = args.iter().take_while(|a| !a.starts_with("--")).count();
    Some((&args[..n], parse_flags(&args[n..])?))
}

fn parse_flags<'a>(flags: &[&'a str]) -> Option<Flags<'a>> {
    let mut out = Flags {
        dry_run: false,
        fix: false,
        profiles: Vec::new(),
        review: None,
        format: Format::Text,
        base: None,
        record: false,
        approvals: None,
    };
    let mut it = flags.iter();
    while let Some(f) = it.next() {
        match *f {
            "--dry-run" => out.dry_run = true,
            "--fix" => out.fix = true,
            "--profile" => out.profiles.push(Chosen::Name(it.next()?)),
            "--profile-file" => out.profiles.push(Chosen::File(it.next()?)),
            "--json" => out.format = Format::Json,
            "--format" => out.format = Format::parse(it.next()?)?,
            "--review" => out.review = Some(*it.next()?),
            "--base" => out.base = Some(*it.next()?),
            "--record" => out.record = true,
            "--approvals" => out.approvals = Some(*it.next()?),
            _ => return None,
        }
    }
    Some(out)
}

fn load_profile(name: &str) -> Result<qed_mda::Profile> {
    Ok(Workspace::on_disk().profile(name)?)
}

/// A profile read from any file (`qed gen --profile-file PATH`, step 50):
/// `{profile_dir}` in its commands stands for the file's directory.
fn load_profile_file(path: &str) -> Result<qed_mda::Profile> {
    Ok(Workspace::on_disk().profile_at(path)?)
}

fn lower(file: &str, profile: &str, format: &str) -> Result<()> {
    if !["json", "markdown"].contains(&format) {
        return Err(format!("unknown format {format:?}: use json or markdown").into());
    }
    let (_, platform) = lower_checked(file, &load_profile(profile)?)?;
    match format {
        "json" => print!("{}", canonical::to_string(&platform)?),
        _ => println!("{}", qed_review::platform(&platform)),
    }
    Ok(())
}

/// Read a model and run the gate on it. Diagnostics are printed, and an
/// error returned, when the gate rejects it.
fn gate_checked(file: &str) -> Result<Model> {
    let made = generating::checked(&Workspace::on_disk(), file, &tools())?;
    explain_model(&made.found, &made.run)?;
    Ok(made.model.expect("it passes the gate"))
}

/// Run the gate on a model, lower it for a profile, and run the platform gate
/// on the result. Diagnostics are printed when a gate rejects.
fn lower_checked(
    file: &str,
    profile: &qed_mda::Profile,
) -> Result<(Model, qed_model::psm::Platform)> {
    let made = generating::lower(&Workspace::on_disk(), file, profile, &tools())?;
    explain(made.refused, &made.found, &made.run, profile)?;
    Ok((
        made.model.expect("it passes the gate"),
        made.platform.expect("it passes the platform gate"),
    ))
}

/// Say which gate refused, and why; nothing when none did.
fn explain(
    refused: Option<generating::Refusal>,
    found: &Found,
    run: &Run,
    profile: &qed_mda::Profile,
) -> Result<()> {
    match refused {
        None => Ok(()),
        Some(generating::Refusal::Model) => explain_model(found, run),
        Some(generating::Refusal::Platform) => {
            eprintln!(
                "qed: the platform model for profile `{}` does not pass the platform gate",
                profile.name
            );
            show(found, Format::Text, run)
        }
    }
}

fn explain_model(found: &Found, run: &Run) -> Result<()> {
    if found.no_error() {
        return Ok(());
    }
    eprintln!("qed: the model does not pass the gate, so nothing is generated from it");
    show(found, Format::Text, run)
}

/// `qed export --ocl FILE.tuml`: OCL's contracts are of one event each, so a
/// machine with states inside others is written flat.
fn export_ocl(file: &str) -> Result<()> {
    let model = qed_model::nested::flat_as_written(&load_model(file)?);
    print!("{}", qed_ocl::export(&model)?);
    Ok(())
}

/// `qed import --ocl FILE.ocl --model MODEL [--out PATCH]`.
fn import_ocl(ocl: &str, model: &str, rest: &[&str]) -> Result<()> {
    let out = match rest {
        [] => None,
        ["--out", f] => Some(*f),
        _ => return Err("usage: qed import --ocl FILE.ocl --model MODEL [--out PATCH]".into()),
    };
    let r = qed_ocl::import(
        &std::fs::read_to_string(model)?,
        &std::fs::read_to_string(ocl)?,
    )
    .map_err(|e| format!("{ocl}: {e}"))?;
    for n in &r.notes {
        eprintln!("note: {n}");
    }
    match (r.patch, out) {
        (None, _) => eprintln!("the OCL says what the model says: no patch"),
        (Some(p), Some(f)) => {
            std::fs::write(f, p)?;
            eprintln!("wrote {f}; apply it with qed apply {model} {f}");
        }
        (Some(p), None) => print!("{p}"),
    }
    Ok(())
}

fn render_page(file: &str) -> Result<()> {
    print!("{}", reading::render(&Workspace::on_disk(), file)?);
    Ok(())
}
