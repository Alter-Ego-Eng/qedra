//! `qed lift DIR --model MODEL --profile P`: lift edits of generated code
//! back into a model patch (roadmap step 18c), or refuse them with the
//! model element each unexplained edit is in. The lift itself is in
//! `qed-roundtrip`; here the cartridges run, the gate checks the lifted
//! model, and edits are traced.

use qed_model::ir::{Model, Severity};
use qed_model::tuml;
use qed_roundtrip::{Files, Hunk, Lifted};
use std::path::Path;

use crate::{Format, Rejected, Result, Sources};

/// The files the profile's cartridges generate from a model, keyed
/// `CARTRIDGE/PATH` as under `generated/PROFILE/NAME/`.
fn generate(model: &Model, p: &qed_mda::Profile) -> std::result::Result<Files, String> {
    let model = &qed_model::lowering::lower(model);
    let platform = match &p.deployment {
        Some(_) => Some(qed_mda::lower(model, p).map_err(|e| e.to_string())?),
        None => None,
    };
    let mut files = Files::new();
    for id in &p.cartridges {
        let out = crate::run_cartridge(id, model, &[], p, platform.as_ref(), &p.cartridges)
            .map_err(|e| e.to_string())?;
        for (path, bytes) in out {
            files.insert(
                format!("{id}/{path}"),
                String::from_utf8_lossy(&bytes).into_owned(),
            );
        }
    }
    Ok(files)
}

pub fn run(dir: &str, args: &[&str]) -> Result<()> {
    let (mut model_file, mut profile, mut out) = (None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--model" => model_file = Some(*it.next().ok_or("--model needs a file")?),
            "--profile" => profile = Some(*it.next().ok_or("--profile needs a name")?),
            "--out" => out = Some(*it.next().ok_or("--out needs a file")?),
            other => return Err(format!("qed lift --model: unexpected argument {other:?}").into()),
        }
    }
    let model_file = model_file.ok_or("qed lift DIR --model MODEL --profile PROFILE")?;
    let p = crate::load_profile(profile.ok_or("qed lift --model needs --profile")?)?;
    if p.output.is_some() {
        return Err(format!("profile `{}` generates from its own models", p.name).into());
    }
    let text = std::fs::read_to_string(model_file)?;
    let model = tuml::parse(&text).map_err(|e| format!("{model_file}: {e}"))?;
    let generated = generate(&model, &p)?;
    let base = Path::new(dir);
    let mut edited = Files::new();
    for path in generated.keys() {
        if let Ok(t) = std::fs::read_to_string(base.join(path)) {
            edited.insert(path.clone(), t);
        }
    }
    let generator = |m: &Model| generate(m, &p);
    match qed_roundtrip::lift(&text, &generator, &edited)? {
        Lifted::Unchanged => {
            eprintln!("qed lift: the code in {dir} matches {model_file}: nothing to lift");
            Ok(())
        }
        Lifted::Refused { unexplained } => {
            refuse(model_file, &text, dir, &edited, &unexplained)?;
            Err(Rejected.into())
        }
        Lifted::Patch {
            model: lifted,
            patch,
            propagated,
        } => {
            let lifted_model = tuml::parse(&lifted)?;
            let diagnostics = crate::run_gate(&lifted_model)?;
            if diagnostics.iter().any(|d| d.severity == Severity::Error) {
                eprintln!(
                    "qed lift: the edit lifts to this patch, but the gate rejects the model it makes:\n"
                );
                eprintln!("{patch}");
                let map = tuml::parse_located(&lifted).ok().map(|(_, m)| m);
                let sources = Sources {
                    model: Some(("(lifted model)", &lifted)),
                    patch: None,
                    map: map.as_ref(),
                };
                crate::report(&diagnostics, &sources, Format::Text)?;
                return Err(Rejected.into());
            }
            match out {
                Some(f) => {
                    std::fs::write(f, &patch)?;
                    eprintln!("qed lift: wrote {f}; apply it with `qed apply {model_file} {f}`");
                }
                None => print!("{patch}"),
            }
            if !propagated.is_empty() {
                eprintln!(
                    "qed lift: regenerating also changes {} other place(s) that come from the same elements:",
                    propagated.len()
                );
                for h in &propagated {
                    eprintln!("  {dir}/{}:{}", h.file, h.new_line);
                }
            }
            Ok(())
        }
    }
}

/// Report edits that no model change reproduces, each with the model
/// element it is in.
fn refuse(model_file: &str, text: &str, dir: &str, edited: &Files, hunks: &[Hunk]) -> Result<()> {
    let map = tuml::parse_located(text).ok().map(|(_, m)| m);
    let lines: Vec<&str> = text.lines().collect();
    eprintln!(
        "qed lift: {} edit(s) in {dir} have no counterpart in the model; change the model instead (`qed apply`), or move the code to a hand-written file behind a port:",
        hunks.len()
    );
    for h in hunks {
        let element = map.as_ref().and_then(|map| {
            let code = edited.get(&h.file)?;
            let line = h.new_line.max(1).min(code.lines().count().max(1));
            let id = crate::trace::element_at(code, line, map)?;
            let pos = map.get(&id)?;
            Some(format!(
                "in model element {id} ({model_file}:{}: {})",
                pos.line,
                lines.get(pos.line as usize - 1).map_or("", |l| l.trim())
            ))
        });
        eprintln!(
            "  {dir}/{}:{}: {}",
            h.file,
            h.new_line,
            element.unwrap_or_else(|| "not traced to a model element".into())
        );
        for l in &h.old {
            eprintln!("    - {l}");
        }
        for l in &h.new {
            eprintln!("    + {l}");
        }
    }
    Ok(())
}
