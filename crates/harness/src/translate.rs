//! `qed translate SOURCE.c|SOURCE.py|SOURCE.rs --out DIR` (steps 20a, 20d,
//! 18d): translation through the model. The hand-written C, Python or Rust is lifted
//! into a model and its binding (`qed_translate`), the Lean gate checks the
//! model, the tests derived from the model run on the source through the
//! binding, the embedded profile generates C and `no_std` Rust from the
//! model, and the same tests run on both. Nothing on the way is trusted by
//! itself: the translation is accepted when the tests agree on the source,
//! the model and the targets. `DIR/report.md` lists the assumptions, the choices, what
//! stayed outside the model, and the conformance results.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use qed_cartridge_api::rust::snake;
use qed_model::{canonical, tuml};
use qed_sim::{Limits, Sim};
use qed_translate::File;

use crate::Result;
use qed_core::report::Format;

/// The C files of a source: the local headers it includes (from its
/// directory), then the source itself.
fn files_of(source: &Path) -> Result<Vec<(String, String)>> {
    let text = std::fs::read_to_string(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let dir = source.parent().unwrap_or(Path::new("."));
    let mut out = Vec::new();
    for l in text.lines() {
        let Some(rest) = l.trim().strip_prefix("#include") else {
            continue;
        };
        let rest = rest.trim();
        if let Some(name) = rest.strip_prefix('"').and_then(|r| r.split('"').next()) {
            let path = dir.join(name);
            if path.is_file() {
                out.push((name.to_string(), std::fs::read_to_string(&path)?));
            }
        }
    }
    let name = source
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    out.push((name, text));
    Ok(out)
}

fn conformance(r: &std::result::Result<qed_sim::c::Report, String>) -> String {
    match r {
        Ok(r) => {
            let verdict = match &r.difference {
                None => "agrees with the model on every step".to_string(),
                Some(d) => format!(
                    "differs from the model after `{}`: model `{}`, code `{}`",
                    d.events.join("; "),
                    d.model,
                    d.code
                ),
            };
            format!(
                "{} tests, {} steps, {}/{} transitions fired: {verdict}",
                r.tests, r.steps, r.fired, r.transitions
            )
        }
        Err(e) => format!("not run: {e}"),
    }
}

pub fn run(source: &str, args: &[&str]) -> Result<()> {
    // `--lift-only`: lift and gate, and stop before anything runs the
    // source (conformance executes it: untrusted code needs a sandbox).
    let lift_only = args.contains(&"--lift-only");
    let args: Vec<&str> = args
        .iter()
        .copied()
        .filter(|a| *a != "--lift-only")
        .collect();
    let out = match args.as_slice() {
        ["--out", dir] => PathBuf::from(dir),
        [] => PathBuf::from("translated"),
        _ => {
            return Err(
                "qed translate SOURCE.c|SOURCE.py|SOURCE.rs [--out DIR] [--lift-only]".into(),
            );
        }
    };
    let src = Path::new(source);
    let python = src.extension().is_some_and(|e| e == "py");
    let rust = src.extension().is_some_and(|e| e == "rs");
    let lang = if python {
        "Python"
    } else if rust {
        "Rust"
    } else {
        "C"
    };
    let files = if python || rust {
        let name = src
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        vec![(
            name,
            std::fs::read_to_string(src).map_err(|e| format!("{source}: {e}"))?,
        )]
    } else {
        files_of(src)?
    };
    let files: Vec<File<'_>> = files
        .iter()
        .map(|(n, t)| File { name: n, text: t })
        .collect();
    let lifted = if python {
        qed_translate::lift_python(&files)?
    } else if rust {
        qed_translate::lift_rust(&files)?
    } else {
        qed_translate::lift(&files)?
    };
    std::fs::create_dir_all(&out)?;
    let name = snake(&lifted.binding.class);
    let model_file = out.join(format!("{name}.tuml"));
    let binding_file = out.join(format!("{name}.binding.json"));
    std::fs::write(&model_file, &lifted.model)?;
    std::fs::write(&binding_file, canonical::to_string(&lifted.binding)?)?;
    println!(
        "lifted {} into {} (binding: {})",
        source,
        model_file.display(),
        binding_file.display()
    );
    let model_path = model_file.to_string_lossy().into_owned();
    let mut report = format!(
        "# Translation of {source}\n\nThe {lang} was lifted into [`{name}.tuml`]({name}.tuml); [`{name}.binding.json`]({name}.binding.json) maps the model onto the {lang}.\n\n"
    );
    // The gate: a refusal is a finding about the source.
    let gate = crate::check(&model_path, Format::Text, &[]);
    if gate.is_err() {
        if python {
            report.push_str("## Gate\n\nThe model does not pass the gate: each problem above is a finding about the Python. Python integers have no bound, so each range was proposed from the values the code gives and compares (the assumptions below); an effect that can leave it (`R.EffectRange`) needs a comparison or an `assert` in the code that bounds it. Fix the Python, then translate again.\n\n## Assumptions\n\n");
            for a in &lifted.binding.assumptions {
                let _ = writeln!(
                    report,
                    "- `{}`: {}; evidence: {}",
                    a.element, a.says, a.evidence
                );
            }
        } else if rust {
            report.push_str("## Gate\n\nThe model does not pass the gate: each problem above is a finding about the Rust. An effect that can leave the range of its Rust type (`R.EffectRange`) panics in a debug build and wraps in a release build, and the model cannot do either. Fix the Rust, or state the behaviour in the model, then translate again.\n");
        } else {
            let _ = write!(
                report,
                "## Gate\n\nThe model does not pass the gate: each problem above is a finding about the C. An effect that can leave the range of its C type (`R.EffectRange`) does what the C language model says ({}), and the model cannot. Fix the C, or state the behaviour in the model, then translate again.\n",
                qed_translate::c_overflow()
            );
        }
        std::fs::write(out.join("report.md"), &report)?;
        return Err("the lifted model does not pass the gate: nothing is generated (see the problems above)".into());
    }
    let _ = write!(
        report,
        "## Gate\n\nThe model passes the Lean gate.\n\n## Assumptions\n\nWhat the {lang} leaves open, proposed from evidence and checked by the gate and by conformance on the {lang}:\n\n"
    );
    for a in &lifted.binding.assumptions {
        let _ = writeln!(
            report,
            "- `{}`: {}; evidence: {}",
            a.element, a.says, a.evidence
        );
    }
    if lifted.binding.assumptions.is_empty() {
        report.push_str("- none\n");
    }
    report.push_str("\n## Choices\n\n");
    // Fields the C reuses, split into one attribute per meaning (step 20c).
    let mut split = false;
    for f in &lifted.binding.attributes {
        if f.states.is_empty()
            || lifted
                .binding
                .attributes
                .iter()
                .find(|g| g.field == f.field)
                .is_some_and(|g| g.attribute != f.attribute)
        {
            continue;
        }
        split = true;
        let parts: Vec<String> = lifted
            .binding
            .attributes
            .iter()
            .filter(|g| g.field == f.field)
            .map(|g| format!("`{}` (held in {})", g.attribute, g.states.join(", ")))
            .collect();
        let _ = writeln!(
            report,
            "- In the model: the {lang} reuses the field `{}` for unrelated values; it is split into {}. Review the names.",
            f.field,
            parts.join(" and ")
        );
    }
    for c in &lifted.choices {
        split = true;
        let _ = writeln!(report, "- In the model: {c}.");
    }
    if !split {
        report.push_str("- In the model: none (no field was split).\n");
    }
    report.push_str("- In the profile: the embedded profile's targets and their rewrites (`model/targets/c.tuml`, `model/targets/rust.tuml`).\n\n## Outside the model\n\n");
    if lifted.outside.is_empty() {
        report.push_str("- Nothing: every function of the object was lifted.\n");
    }
    for o in &lifted.outside {
        let _ = writeln!(report, "- {o}: not translated.");
    }
    report.push_str("\n## Conformance\n\n");
    if lift_only {
        report.push_str("- Not run (`--lift-only`): the source was not executed.\n");
        std::fs::write(out.join("report.md"), &report)?;
        println!("lifted and gated; conformance not run (--lift-only)");
        return Ok(());
    }
    // The source, through its binding.
    let text = std::fs::read_to_string(&model_file)?;
    let model = tuml::parse(&text).map_err(|e| format!("{model_path}: {e}"))?;
    let model = qed_model::lowering::lower(&model);
    let sims = Sim::classes(&model)?;
    let sim = sims
        .first()
        .ok_or("the lifted model has no class with a state machine")?;
    let dir = src.parent().unwrap_or(Path::new("."));
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let on_source = if python {
        qed_sim::python::conform(sim, dir, &lifted.binding, Limits::default())
    } else if rust {
        qed_sim::rust_source::conform(sim, dir, &lifted.binding, Limits::default())
    } else {
        qed_sim::c::conform_foreign(sim, dir, &lifted.binding, Limits::default())
    };
    let line = conformance(&on_source);
    println!("source {lang}: {line}");
    let _ = writeln!(report, "- The source {lang}: {line}.");
    // The target, generated from the model.
    let generated = out.join("generated");
    crate::generate(
        &crate::load_profile("embedded")?,
        "embedded",
        Some(&model_path),
        Some(&generated.to_string_lossy()),
        false,
    )?;
    println!("generated C and no_std Rust into {}", generated.display());
    let on_target = qed_sim::c::conform(
        sim,
        &generated.join("c-embedded"),
        &snake(&model.name),
        Limits::default(),
    );
    let line = conformance(&on_target);
    println!("generated C: {line}");
    let _ = writeln!(report, "- The generated C: {line}.");
    let on_rust = qed_sim::rust::conform(sim, &generated.join("rust-no-std"), Limits::default());
    let line = conformance(&on_rust);
    println!("generated Rust: {line}");
    let _ = writeln!(report, "- The generated `no_std` Rust: {line}.");
    std::fs::write(out.join("report.md"), &report)?;
    println!("report: {}", out.join("report.md").display());
    let differs = |r: &std::result::Result<qed_sim::c::Report, String>| !matches!(r, Ok(r) if r.difference.is_none());
    if differs(&on_source) || differs(&on_target) || differs(&on_rust) {
        return Err("the translation is not accepted: the tests do not agree on the source, the model and the target".into());
    }
    println!("the translation is accepted: the source, the model and the target agree");
    Ok(())
}
