//! `qed`: the harness command line.

use std::process::ExitCode;

mod agents;
mod architecture;
mod change;
mod command;
mod command_test;
mod conform;
mod contract;
mod gatefix;
mod impact;
mod lift;
mod lsp;
mod mcp;
mod preferences;
mod report;
mod roundtrip;
mod sha256;
mod tokens;
mod trace;
mod transform;
mod translate;

use qed_model::{
    canonical,
    ir::{Diagnostic, Model, Severity},
    tuml,
};
use report::{Format, Sources};

mod reference;
use reference::*;

mod patching;
use patching::*;

mod checking;
use checking::*;

const USAGE: &str = "\
usage:
  qed parse FILE.tuml       print the canonical IR JSON of a model
  qed fmt [--canonical] FILE.tuml...
                            rewrite models in canonical layout, keeping
                            accepted phrases as written (--canonical: the
                            canonical phrases too)
  qed fmt --check [--canonical] FILE...
                            fail if any model is not formatted so
  qed ir fmt FILE           rewrite an IR JSON file in canonical form
  qed ir check-fmt FILE...  fail if any IR JSON file is not canonical
  qed ir compact FILE       print an IR JSON file compactly with sorted keys
  qed ir expand FILE        the same with derived values and calls expanded
  qed ir lower FILE         the model (.tuml or IR JSON) as the gate, the
                            generators and the interpreter read it: measures
                            with decimals as counts of their resolution, and
                            derived values, calls, conversions and timed
                            transitions expanded
  qed gen PROFILE [--model MODEL] [--out DIR] [--check]
                            generate artifacts for profiles/PROFILE.toml; a
                            deployment profile lowers MODEL (gates included)
                            into generated/PROFILE/<service>/<cartridge>/
  qed gen --profile-file PATH [--model MODEL] [--out DIR] [--check]
                            the same with a profile kept anywhere (in another
                            repository); {profile_dir} in a command's program
                            is the profile file's directory
  qed command-test (PROFILE | --profile-file PATH) --model MODEL
           [--cartridge NAME] [--format text|json]
                            the conformance test of command cartridges: run
                            each twice on MODEL, report every rule of
                            qed.command.v1 broken (pin, schema, paths,
                            refusals, determinism)
                            (or DIR/<cartridge>/); --check: fail if the
                            committed output differs
  qed check FILE|DIR [--format text|json|markdown] [--profile P]...
            [--profile-file PATH]...
                            (a directory: every model, then the models together)
                            run the Lean verification gate on a model
                            (.tuml or IR JSON; *.psm.json: the platform gate;
                            a target model or *.target.json: the target gate);
                            exit 1 if any error. Each problem points at its
                            line (--json = --format json). --profile P adds
                            what P's lowering, platform gate and cartridges
                            refuse, so one report holds every problem;
                            --profile-file PATH the same for a profile kept
                            anywhere
  qed change MODEL.tuml (--request TEXT | --request-file FILE) SOURCE
             [--rounds N] [--transcript FILE.json] [--review FILE.md] [--dry-run]
             [--profile P]...
                            the change loop: a source proposes a patch, the
                            grammar and the Lean gate (and with --profile, the
                            profile's generators) check it, every problem
                            goes back to the source, up to N rounds (default
                            3); MODEL is rewritten only by a patch that passes.
                            SOURCE: --patches FILE... (recorded, one per round)
                            | --command CMD (JSON request on stdin, patch on
                            stdout) | --claude [--llm-model ID] [--effort E]
  qed language [--format json|textmate|editor] [--check]
                            the words of the language and their roles, from
                            the grammar; editor support generated from them;
                            --check runs the Lean language gate
  qed lsp                   a language server for .tuml and .tpatch files
                            (standard input and output): diagnostics,
                            completion, hover, definition, outline
  qed mcp                   a Model Context Protocol server for coding agents
                            (standard input and output): context, grammar,
                            check, apply, review, render, generate, complete
  qed guard                 a hook for coding agents' file edits (JSON on
                            standard input): refuses edits of generated files
                            and existing models (exit 2, reason on stderr);
                            QED_GUARD_EXEMPT=prefix:prefix allows some models
  qed agent-files [--check] render integrations/instructions.md as the Claude
                            Code skill, AGENTS.md and GEMINI.md
  qed fix MODEL.tuml [--patch PATCH.tpatch] [--dry-run]
                            apply the fixes that are the only plausible ones
                            (a misspelled name with one nearest name of the
                            right kind) to the model, or to the patch; then
                            list the problems left, with suggested fixes
  qed apply MODEL.tuml PATCH.tpatch [--fix] [--dry-run] [--format F] [--review FILE.md]
                            apply a patch, run the gate, and rewrite the
                            model only if the gate passes (--dry-run: print
                            the patched model instead of writing it;
                            --fix: correct misspelled names that have one
                            plausible correction first; --review: write the
                            review page of the change)
  qed lower MODEL --profile NAME [--format json|markdown]
                            run the gate, lower the model for
                            profiles/NAME.toml to its platform-specific model,
                            and run the platform gate on the result
  qed render MODEL          print the documentation page of a model
                            (Markdown with Mermaid diagrams)
  qed diff OLD (NEW | --patch PATCH) [--format markdown|term|json]
           [--color auto|always|never] [--impact] [--profile P]...
           [--because TEXT]
                            the review of a change: a badge, one sentence per
                            change (renames and moves found), and the merged
                            diagram (markdown, for GitHub and pages), coloured
                            boxes (term), or the change set (json; --json);
                            hazards first; --impact: the generated files each
                            profile changes (or those of --profile); --because:
                            the requester's rationale, labelled
  qed view MODEL --target c|rust|systemverilog|wit [--procedures [--transformed]]
                            print the bounded view of a model for a
                            fixed-size target (JSON): what its cartridge
                            generates from, or why the target refuses it;
                            --procedures: what each event does (step 21),
                            after the target's rewrites; --transformed: before
  qed trace MODEL [FILE:LINE...]
                            the model element a place in generated code comes
                            from, and its line in MODEL; without places,
                            each finding read from standard input (gcc,
                            clippy, cppcheck, Verilator) followed by it
  qed trace MODEL --dir DIR the trace of every file generated in DIR (JSON,
                            model/self/trace.tuml): spans of lines and the
                            model element each comes from
  qed lift DIR [--lang L,..] the structure of a codebase (Python, Rust, C, C++)
                            as a concept graph (canonical JSON; deterministic)
  qed lift DIR --tuml OUT   one structure-level model per module; check them
                            together with `qed check OUT`
  qed lift DIR --check [--format text|json]
                            imports that name nothing, functions declared and
                            defined nowhere
  qed lift DIR --outline FILE     signatures and docstrings of one file
  qed lift DIR --impact FILE:LINE... [--depth N]
                            the concepts and tests that depend on those lines
  qed lift DIR --rank TEXTFILE [--top N]
                            the files a text (an issue) is about, ranked
  qed lift DIR --model MODEL --profile PROFILE [--out PATCH]
                            lift edits of code generated into DIR back into
                            a patch of MODEL, checked by regeneration and the
                            gate; or refuse each edit, with its model element
  qed lift --tokens FILE.json... [--theme NAME=FILE.json]... [--model NAME]
          [--out MODEL.tuml | --check] [--format text|json]
                            design tokens (W3C DTCG) as a model of instances
                            of the design classes; checks that aliases
                            resolve without cycles, colours are valid and the
                            declared text and background pairs reach the WCAG
                            2.2 contrast ratio
  qed transform FILE.tuml --input JSON... [--entry LABEL]
                            run a model transformation written in qed
                            (model/transformations/) on canonical JSON
                            instances of its source metamodels; --entry
                            starts from the mapping labelled LABEL
  qed export --alf FILE.tuml
                            the model in OMG's Alf, made by the transformation
                            model/transformations/alf.tuml and printed by the
                            grammar model/grammar/alf.print.ebnf (step 54c)
  qed export --ocl FILE.tuml
                            print the model's rules, ranges, initial values,
                            events and operation contracts as OCL 2.4
  qed import --ocl FILE.ocl --model MODEL [--out PATCH]
                            read OCL constraints back into a patch of MODEL
                            (applied by qed apply); refuses OCL outside
                            qed's two-valued subset, with the reason
  qed translate SOURCE.c|SOURCE.py|SOURCE.rs [--out DIR] [--lift-only]
                            translate hand-written embedded C, Python or Rust
                            through the model: lift it (state idiom) into a
                            model and a binding, gate the model, run the
                            tests derived from it on the source, generate C
                            and no_std Rust, run the tests on both;
                            DIR/report.md lists assumptions and results;
                            --lift-only stops after the gate (the source
                            is never executed)
  qed conform DIR --model MODEL [--binding BINDING.json]
                            run tests derived from MODEL on the embedded C in
                            DIR (generated or edited), or the no_std Rust
                            crate DIR, and on the model; the first step where
                            they differ (needs gcc or rustc); with --binding,
                            hand-written C or Python (`qed translate`)
  qed context MODEL [--detail structure|summary|full]
                            print the model as an LLM should see it: without
                            descriptions, with their first sentence, or in full
  qed grammar model|patch|target|transformation|FILE.ebnf [--format ebnf|gbnf|lark|bnf] [--vocabulary MODEL.tuml] [--check]
                            print the grammar for constrained decoding; with a
                            vocabulary, patch targets must be the model's names
                            (bnf: plain BNF as JSON, model/self/grammars.tuml);
                            --check: the Lean grammar gate, rules that derive
                            no text, and the choices the next word does not
                            decide (LL(1) conflicts); FILE.ebnf: a grammar
                            written in ISO EBNF, read into the printing form
  qed schema [--platform|--target|--view]
                            print the JSON Schema of the IR in one file (or of
                            the platform-specific model, target models, or
                            bounded views)
  qed schema --dir DIR [--check]
                            write every schema into DIR, the IR in one file per
                            package (ir/*.v1.schema.json); --check compares
  qed profile NAME          print profiles/NAME.toml as an instance of its
                            metamodel (model/self/profile.tuml), canonical JSON
  qed cartridges            list registered cartridges
  qed architecture [--check] [--format text|markdown]
                            measure how much of qed is generated or written in
                            qed, a port, the trusted base or hand-written
                            (model/self/architecture.tuml); --check: fail if a
                            source file belongs to no part, a path or model is
                            missing, or a crate's dependencies differ
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // The JSON contract (`qed.v1`) names the command and the file.
    if let [command @ ("parse" | "check" | "apply"), file, ..] = args.as_slice() {
        contract::start(command, file);
    }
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
        ["apply", model, patch, flags @ ..] => match parse_flags(flags) {
            Some(f) => apply(model, patch, f),
            None => {
                eprint!("{USAGE}");
                return ExitCode::from(2);
            }
        },
        ["change", model, rest @ ..] => change::run(model, rest),
        ["fix", model, rest @ ..] => fix(model, rest),
        ["lsp"] => lsp::run(),
        ["mcp"] => mcp::run(),
        ["guard"] => agents::guard(),
        ["agent-files", rest @ ..] => agents::agent_files(rest),
        ["--help" | "-h" | "help"] => {
            print!("{USAGE}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("qed {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["language", rest @ ..] => language(rest),
        ["rules", rest @ ..] => rules(rest),
        ["architecture", rest @ ..] => architecture::run(rest),
        ["render", file] => render_page(file),
        ["lower", file, "--profile", profile] => lower(file, profile, "json"),
        ["lower", file, "--profile", profile, "--format", format] => lower(file, profile, format),
        ["diff", old, rest @ ..] => diff_command(old, rest),
        ["trace", model, places @ ..] => trace::run(model, places).map_err(Into::into),
        ["lift", "--tokens", rest @ ..] => tokens::run(rest),
        ["lift", dir, rest @ ..] if rest.contains(&"--model") => roundtrip::run(dir, rest),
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
        ["context", file] => context(file, "full"),
        ["context", file, "--detail", level] => context(file, level),
        ["check", file, flags @ ..] => match parse_flags(flags) {
            Some(Flags {
                dry_run: false,
                fix: false,
                review: None,
                format,
                profiles,
            }) => check(file, format, &profiles),
            _ => {
                eprint!("{USAGE}");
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
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.is::<Rejected>() => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("qed: {e}");
            ExitCode::FAILURE
        }
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Canonical form of an IR file: a platform model for `*.psm.json`, a domain
/// model otherwise.
fn reformat(file: &str, text: &str) -> Result<String> {
    Ok(if file.ends_with(".psm.json") {
        canonical::reformat::<qed_model::psm::Platform>(text)?
    } else if file.ends_with(".target.json") {
        canonical::reformat::<qed_model::target::Target>(text)?
    } else {
        canonical::reformat::<Model>(text)?
    })
}

fn ir_fmt(file: &str) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    std::fs::write(file, reformat(file, &text)?)?;
    Ok(())
}

fn ir_check_fmt(files: &[&str]) -> Result<()> {
    let mut bad = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(file)?;
        if reformat(file, &text)? != text {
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

/// The model with derived values and calls expanded, compactly: what
/// `qed-check --expand` gives (the IR agreement script compares them).
/// `qed ir lower FILE`: the lowered model ([`qed_model::lowering::lower`]),
/// as canonical JSON, so that a tool reads the values the gate checks
/// (step 49: ink) instead of mirroring the lowering.
fn ir_lower(file: &str) -> Result<()> {
    let model = if file.ends_with(".tuml") {
        load_model(file)?
    } else {
        canonical::from_str::<Model>(&std::fs::read_to_string(file)?)?
    };
    print!(
        "{}",
        canonical::to_string(&qed_model::lowering::lower(&model))?
    );
    Ok(())
}

fn ir_expand(file: &str) -> Result<()> {
    let model = canonical::from_str::<Model>(&std::fs::read_to_string(file)?)?;
    let model = qed_model::units::expand(&qed_model::invoke::expand(&qed_model::derived::expand(
        &model,
    )));
    println!("{}", serde_json::to_string(&serde_json::to_value(&model)?)?);
    Ok(())
}

fn parse(file: &str, format: Format) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    if format == Format::Json {
        return parse_json(file, &text);
    }
    if tuml::target::is_target(&text) {
        let target = tuml::target::parse(&text).map_err(|e| format!("{file}: {e}"))?;
        print!("{}", canonical::to_string(&target)?);
        return Ok(());
    }
    if tuml::transformation::is_transformation(&text) {
        let t = tuml::transformation::parse(&text).map_err(|e| format!("{file}: {e}"))?;
        print!("{}", canonical::to_string(&t)?);
        return Ok(());
    }
    let model = tuml::parse_with(&text, &used_of(file)?).map_err(|e| format!("{file}: {e}"))?;
    print!("{}", canonical::to_string(&model)?);
    Ok(())
}

/// `qed parse FILE --format json`: the contract's object, with the canonical
/// IR as `model` when the text reads as a model, else every problem reading
/// it. The gate is not run (`qed check` runs it).
fn parse_json(file: &str, text: &str) -> Result<()> {
    let model = if tuml::target::is_target(text) {
        tuml::target::parse(text)
            .map_err(|e| format!("{file}: {e}"))
            .and_then(|t| canonical_value(&t).map_err(|e| e.to_string()))?
    } else if tuml::transformation::is_transformation(text) {
        tuml::transformation::parse(text)
            .map_err(|e| format!("{file}: {e}"))
            .and_then(|t| canonical_value(&t).map_err(|e| e.to_string()))?
    } else {
        match tuml::parse_all_with(text, &used_of(file)?) {
            Ok((m, _)) => canonical_value(&m)?,
            Err(problems) => {
                let r = report::Reading {
                    problems: &problems,
                    model: (file, text),
                    patch: None,
                };
                print!("{}", r.render(Format::Json));
                return Err(Rejected.into());
            }
        }
    };
    contract::set("model", model);
    print!("{}", contract::render(serde_json::Value::Null));
    Ok(())
}

/// A value as canonical JSON, read back as a JSON value.
fn canonical_value<T: serde::Serialize>(t: &T) -> Result<serde_json::Value> {
    Ok(serde_json::from_str(&canonical::to_string(t)?)?)
}

/// The models a model file uses, with what they use (step 32a).
pub(crate) fn used_of(file: &str) -> Result<Vec<Model>> {
    Ok(tuml::workspace::used_models(std::path::Path::new(file))?)
}

/// `qed fmt`: the canonical layout, keeping accepted phrases as written;
/// `--canonical`: the canonical phrases too (step 29d).
fn fmt(files: &[&str], check: bool, canonical: bool) -> Result<()> {
    let mut bad = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(file)?;
        let printed = if tuml::target::is_target(&text) {
            tuml::target::print(&tuml::target::parse(&text).map_err(|e| format!("{file}: {e}"))?)
        } else if tuml::transformation::is_transformation(&text) {
            tuml::transformation::print(
                &tuml::transformation::parse(&text).map_err(|e| format!("{file}: {e}"))?,
            )
        } else {
            if canonical {
                let model =
                    tuml::parse_with(&text, &used_of(file)?).map_err(|e| format!("{file}: {e}"))?;
                tuml::print(&model).map_err(|e| format!("{file}: {e}"))?
            } else {
                tuml::format_with(&text, &used_of(file)?).map_err(|e| format!("{file}: {e}"))?
            }
        };
        if printed != text {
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
    let mut stale = Vec::new();
    if let Some(output) = &p.output {
        if model.is_some() || out.is_some() {
            return Err(format!("profile `{profile}` generates from its own models").into());
        }
        for model_path in &p.models {
            // Each model on its own, with the models it uses (step 32a).
            let used = used_of(model_path)?;
            let model = tuml::parse_with(&std::fs::read_to_string(model_path)?, &used)
                .map_err(|e| format!("{model_path}: {e}"))?;
            for id in &p.cartridges {
                let files = run_cartridge(id, &model, &used, p, None, &p.cartridges)?;
                sync_files(&files, std::path::Path::new(output), check, &mut stale)?;
            }
        }
    } else if p.deployment.is_none() {
        // A target without a platform model (embedded firmware): the
        // cartridges work on the checked domain model alone.
        let Some(model_path) = model else {
            return Err(format!(
                "profile `{profile}` generates from a domain model: add --model FILE"
            )
            .into());
        };
        let model = gate_checked(model_path)?;
        let base = match out {
            Some(dir) => std::path::PathBuf::from(dir),
            None => std::path::Path::new("generated")
                .join(&p.name)
                .join(qed_cartridge_api::rust::snake(&model.name)),
        };
        for id in &p.cartridges {
            let files = run_cartridge(id, &model, &[], p, None, &p.cartridges)?;
            sync_files(&files, &base.join(id), check, &mut stale)?;
        }
    } else {
        let Some(model_path) = model else {
            return Err(
                format!("profile `{profile}` lowers a domain model: add --model FILE").into(),
            );
        };
        let (model, platform) = lower_checked(model_path, p)?;
        let base = match out {
            Some(dir) => std::path::PathBuf::from(dir),
            None => std::path::Path::new("generated")
                .join(&p.name)
                .join(&platform.name),
        };
        for id in &p.cartridges {
            let files = run_cartridge(id, &model, &[], p, Some(&platform), &p.cartridges)?;
            sync_files(&files, &base.join(id), check, &mut stale)?;
        }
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

fn run_cartridge(
    id: &str,
    model: &Model,
    used: &[Model],
    p: &qed_mda::Profile,
    platform: Option<&qed_model::psm::Platform>,
    cartridges: &[String],
) -> Result<command::Files> {
    let profile = p.name.as_str();
    if let Some(c) = p.commands.get(id) {
        if qed_codegen::find(id).is_some() {
            return Err(format!(
                "command `{id}` has the name of a cartridge of qed; give it another name"
            )
            .into());
        }
        let model = qed_model::lowering::lower(&tuml::workspace::compose(model, used));
        return command::run(id, c, &model, p);
    }
    let cartridge = qed_codegen::find(id).ok_or_else(|| format!("unknown cartridge `{id}`"))?;
    let mut out = qed_cartridge_api::Emitter::default();
    let model = &qed_model::lowering::lower(model);
    cartridge
        .generate(
            &qed_cartridge_api::Input {
                used,
                model,
                profile,
                platform,
                cartridges,
                settings: Some(p),
            },
            &mut out,
        )
        .map_err(|e| format!("cartridge `{id}`: {e}"))?;
    Ok(out
        .files()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone().into_bytes()))
        .collect())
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

/// The Lean gate executable: `$QED_CHECK`, the in-tree build, or `qed-check` on `PATH`.
fn gate_command() -> std::path::PathBuf {
    if let Some(p) = std::env::var_os("QED_CHECK") {
        return p.into();
    }
    let local = std::path::Path::new("lean/.lake/build/bin/qed-check");
    if local.exists() {
        return local.into();
    }
    // A release archive puts the gate next to qed.
    let beside = std::env::current_exe().ok().and_then(|exe| {
        let p = exe.with_file_name(format!("qed-check{}", std::env::consts::EXE_SUFFIX));
        p.exists().then_some(p)
    });
    beside.unwrap_or_else(|| "qed-check".into())
}

fn load_model(file: &str) -> Result<Model> {
    let text = std::fs::read_to_string(file)?;
    if file.ends_with(".tuml") {
        Ok(tuml::parse_with(&text, &used_of(file)?).map_err(|e| format!("{file}: {e}"))?)
    } else {
        Ok(canonical::from_str(&text)?)
    }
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
}

fn parse_flags<'a>(flags: &[&'a str]) -> Option<Flags<'a>> {
    let mut out = Flags {
        dry_run: false,
        fix: false,
        profiles: Vec::new(),
        review: None,
        format: Format::Text,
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
            _ => return None,
        }
    }
    Some(out)
}

fn load_profile(name: &str) -> Result<qed_mda::Profile> {
    load_profile_file(&format!("profiles/{name}.toml"))
}

/// A profile read from any file (`qed gen --profile-file PATH`, step 50):
/// `{profile_dir}` in its commands stands for the file's directory.
fn load_profile_file(path: &str) -> Result<qed_mda::Profile> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut p = qed_mda::Profile::parse(&text).map_err(|e| format!("{path}: {e}"))?;
    let dir = match std::path::Path::new(path).parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => std::path::Path::new("."),
    };
    p.dir = Some(std::fs::canonicalize(dir).map_err(|e| format!("{path}: {e}"))?);
    Ok(p)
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
    let text = std::fs::read_to_string(file)?;
    let (model, map) = if file.ends_with(".tuml") {
        // A domain model is generated with the types it uses (step 32a).
        let used = used_of(file)?;
        let (m, map) =
            tuml::parse_located_with(&text, &used).map_err(|e| format!("{file}: {e}"))?;
        (tuml::workspace::compose(&m, &used), Some(map))
    } else {
        (canonical::from_str(&text)?, None)
    };
    let diagnostics = run_gate(&model)?;
    if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        eprintln!("qed: the model does not pass the gate, so nothing is generated from it");
        let sources = Sources {
            model: Some((file, &text)),
            patch: None,
            map: map.as_ref(),
        };
        report(&diagnostics, &sources, Format::Text)?;
    }
    Ok(model)
}

/// Run the gate on a model, lower it for a profile, and run the platform gate
/// on the result. Diagnostics are printed when a gate rejects.
fn lower_checked(
    file: &str,
    profile: &qed_mda::Profile,
) -> Result<(Model, qed_model::psm::Platform)> {
    let model = qed_model::lowering::lower(&gate_checked(file)?);
    let platform = qed_mda::lower(&model, profile).map_err(|e| format!("{file}: {e}"))?;
    // The platform gate checks the result independently of the lowering:
    // a profile cannot weaken security by design without being stopped.
    let diagnostics = run_platform_gate(&platform)?;
    if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        eprintln!(
            "qed: the platform model for profile `{}` does not pass the platform gate",
            profile.name
        );
        report(&diagnostics, &Sources::default(), Format::Text)?;
    }
    Ok((model, platform))
}

/// `qed export --ocl FILE.tuml`.
fn export_ocl(file: &str) -> Result<()> {
    print!("{}", qed_ocl::export(&load_model(file)?)?);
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
    println!("{}", qed_review::document(&load_model(file)?)?);
    Ok(())
}

/// Run the Lean gate on a model and return its diagnostics.
fn run_gate(model: &Model) -> Result<Vec<Diagnostic>> {
    // The gate reads derived values where they are used; it checks and
    // expands calls of library operations itself.
    let model = &qed_model::lowering::for_gate(model);
    let mut diagnostics = run_checker(&[], &canonical::to_string(model)?)?;
    // QED_HINTS=generic keeps the Lean gate's own hints (for benchmarks).
    if std::env::var("QED_HINTS").as_deref() != Ok("generic") {
        gatefix::concrete(model, &mut diagnostics);
    }
    Ok(diagnostics)
}

/// Run the Lean platform gate on a platform-specific model.
fn run_platform_gate(platform: &qed_model::psm::Platform) -> Result<Vec<Diagnostic>> {
    run_checker(&["--platform"], &canonical::to_string(platform)?)
}
