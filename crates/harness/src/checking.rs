//! `qed check`: the gate on a model or an assembly, with profile diagnostics.

use super::*;
use crate::unbounded;

/// A profile `qed check` adds the refusals of: by name (`--profile NAME`,
/// `profiles/NAME.toml`) or by file (`--profile-file PATH`, a profile kept
/// anywhere, as `qed gen --profile-file`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Chosen<'a> {
    Name(&'a str),
    File(&'a str),
}

impl Chosen<'_> {
    /// The profile and the name its diagnostics carry.
    fn load(self) -> Result<(String, qed_mda::Profile)> {
        match self {
            Chosen::Name(name) => Ok((name.to_string(), load_profile(name)?)),
            Chosen::File(path) => {
                let p = load_profile_file(path)?;
                Ok((p.name.clone(), p))
            }
        }
    }
}

pub(super) fn check(file: &str, format: Format, profiles: &[Chosen<'_>]) -> Result<()> {
    // A profile that cannot be read fails before the gate runs.
    let profiles = profiles
        .iter()
        .map(|c| c.load())
        .collect::<Result<Vec<_>>>()?;
    let profiles = &profiles[..];
    if std::path::Path::new(file).is_dir() {
        return check_assembly(file, format, profiles);
    }
    if file.ends_with(".psm.json") {
        let platform: qed_model::psm::Platform =
            canonical::from_str(&std::fs::read_to_string(file)?)?;
        return report(&run_platform_gate(&platform)?, &Sources::default(), format);
    }
    if file.ends_with(".target.json") {
        let target: qed_model::target::Target =
            canonical::from_str(&std::fs::read_to_string(file)?)?;
        return report(&run_target_gate(&target)?, &Sources::default(), format);
    }
    if file.ends_with(".tuml") {
        let text = std::fs::read_to_string(file)?;
        if tuml::target::is_target(&text) {
            let target = tuml::target::parse(&text).map_err(|e| format!("{file}: {e}"))?;
            return report(&run_target_gate(&target)?, &Sources::default(), format);
        }
        if tuml::transformation::is_transformation(&text) {
            return transform::check(file);
        }
        // Every problem at once: all syntax errors (the parser resumes at the
        // next declaration), or else every name that does not resolve.
        let used = used_of(file)?;
        let (model, map) = match tuml::parse_all_with(&text, &used) {
            Ok(m) => m,
            Err(problems) => {
                let r = report::Reading {
                    problems: &problems,
                    model: (file, &text),
                    patch: None,
                };
                print!("{}", r.render(format));
                return Err(Rejected.into());
            }
        };
        let sources = Sources {
            model: Some((file, &text)),
            patch: None,
            map: Some(&map),
        };
        // The gate reads the model with the types it uses (step 32a).
        tuml::workspace::forward_declarations_hold(&model, &used)
            .map_err(|e| format!("{file}: {e}"))?;
        let composed = tuml::workspace::compose(&model, &used);
        let mut diagnostics = run_gate(&composed)?;
        for (name, p) in profiles {
            diagnostics.extend(diagnostics_of(&model, name, p)?);
        }
        // Preferences on instances (step 49), once the model passes.
        let evaluations = if diagnostics.iter().any(|d| d.severity == Severity::Error) {
            Vec::new()
        } else {
            let models: Vec<&Model> = std::iter::once(&model).chain(used.iter()).collect();
            preferences::evaluate(&composed, &models)?
        };
        if format == Format::Json && !evaluations.is_empty() {
            contract::set("evaluations", serde_json::to_value(&evaluations)?);
        }
        let result = report(&diagnostics, &sources, format);
        if format == Format::Text {
            print!("{}", preferences::text(&evaluations));
        }
        // Hints (step 29c): shorter canonical phrases, never errors.
        if format == Format::Text {
            for h in tuml::hints(&text, false) {
                println!(
                    "{file}:{}:{}: hint: {}",
                    h.pos.line,
                    h.pos.column,
                    h.message()
                );
            }
            // Likely duplicates (step 37b), with the word table.
            if let Some(lx) = report::lexicon() {
                for d in qed_model::duplicates::find(&model, lx) {
                    let pos = map.get(&d.element);
                    println!(
                        "{file}:{}:{}: hint: {}",
                        pos.map_or(1, |p| p.line),
                        pos.map_or(1, |p| p.column),
                        d.message
                    );
                }
            }
        }
        result
    } else {
        report(&run_gate(&load_model(file)?)?, &Sources::default(), format)
    }
}

/// `qed check DIR`: every model under DIR (models of the modules of one
/// codebase or system) through the gate, then the assembly gate on them
/// together: `uses` names a model of the assembly, names are unique, and
/// models that depend on each other in a cycle are reported.
pub(super) fn check_assembly(
    dir: &str,
    format: Format,
    profiles: &[(String, qed_mda::Profile)],
) -> Result<()> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let p = e?.path();
            if p.is_dir() {
                walk(&p, out)?;
            } else if p.extension().is_some_and(|x| x == "tuml") {
                out.push(p);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(std::path::Path::new(dir), &mut files)?;
    files.sort();
    let mut diagnostics = Vec::new();
    let mut locations = Vec::new();
    let mut models: Vec<(String, String, Model)> = Vec::new();
    let mut unreadable = false;
    for f in &files {
        let path = f.display().to_string();
        let text = std::fs::read_to_string(f)?;
        if tuml::target::is_target(&text) || tuml::transformation::is_transformation(&text) {
            continue;
        }
        let used = used_of(&path)?;
        let (model, map) = match tuml::parse_all_with(&text, &used) {
            Ok(m) => m,
            Err(problems) => {
                let r = report::Reading {
                    problems: &problems,
                    model: (&path, &text),
                    patch: None,
                };
                print!("{}", r.render(format));
                unreadable = true;
                continue;
            }
        };
        let sources = Sources {
            model: Some((&path, &text)),
            patch: None,
            map: Some(&map),
        };
        tuml::workspace::forward_declarations_hold(&model, &used)
            .map_err(|e| format!("{path}: {e}"))?;
        let mut found = run_gate(&tuml::workspace::compose(&model, &used))?;
        for (name, p) in profiles {
            found.extend(diagnostics_of(&model, name, p)?);
        }
        locations.extend(found.iter().map(|d| sources.locate(d)));
        diagnostics.extend(found);
        models.push((path, text, model));
    }
    let json = models
        .iter()
        .map(|(_, _, m)| canonical::to_string(m))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let assembly = run_checker(&["--assembly"], &format!("[{}]", json.join(",")))?;
    for d in &assembly {
        // An assembly diagnostic names a model: point at its header.
        let at = models.iter().find(|(_, _, m)| m.name == d.element);
        locations.push(at.map(|(path, text, _)| report::Location {
            file: path.clone(),
            line: 1,
            column: 7,
            source: text.lines().next().unwrap_or("").to_string(),
        }));
    }
    diagnostics.extend(assembly);
    let passes = !unreadable && !diagnostics.iter().any(|d| d.severity == Severity::Error);
    match format {
        Format::Text => {
            let text = report::text(&diagnostics, &locations);
            let pass = "qed: the model passes the gate\n";
            print!("{}", text.strip_suffix(pass).unwrap_or(&text));
            if passes {
                println!("qed: {} models pass the gate together", models.len());
            }
        }
        Format::Json => print!(
            "{}",
            contract::render(report::json(&diagnostics, &locations))
        ),
        Format::Markdown => print!("{}", report::markdown(&diagnostics, &locations)),
    }
    if !passes {
        return Err(Rejected.into());
    }
    Ok(())
}

/// What a profile refuses in a model, as diagnostics: the lowering, the
/// platform gate, and each cartridge (rule `Gen.<cartridge>`), so one report
/// holds every problem. Cartridges also run when the Lean gate rejects the
/// model (a cartridge that fails on such a model is skipped).
pub(super) fn profile_diagnostics(model: &Model, name: &str) -> Result<Vec<Diagnostic>> {
    diagnostics_of(model, name, &load_profile(name)?)
}

/// [`profile_diagnostics`] of a profile already read, named `name`.
fn diagnostics_of(model: &Model, name: &str, p: &qed_mda::Profile) -> Result<Vec<Diagnostic>> {
    let model = &qed_model::lowering::lower(model);
    let mut out = unbounded::warnings(model, &p.cartridges);
    let error = |element: &str, rule: String, message: String| Diagnostic {
        element: element.to_string(),
        rule,
        severity: Severity::Error,
        message,
        hint: None,
    };
    let platform = if p.deployment.is_some() {
        match qed_mda::lower(model, p) {
            Ok(platform) => {
                out.extend(run_platform_gate(&platform)?);
                Some(platform)
            }
            // Every reason, each at its element.
            Err(e) => {
                for problem in e.problems {
                    out.push(error(
                        &problem.element,
                        format!("Lower.{name}"),
                        problem.message,
                    ));
                }
                return Ok(out);
            }
        }
    } else {
        None
    };
    for id in &p.cartridges {
        let Some(cartridge) = qed_codegen::find(id) else {
            continue;
        };
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut emitter = qed_cartridge_api::Emitter::default();
            cartridge.run(
                &qed_cartridge_api::Input {
                    used: &[],
                    model,
                    profile: name,
                    platform: platform.as_ref(),
                    cartridges: &p.cartridges,
                    settings: Some(p),
                },
                &mut emitter,
            )
        }));
        match run {
            Ok(Err(qed_cartridge_api::CartridgeError::Unsupported { element, reason })) => {
                out.push(error(&element, format!("Gen.{id}"), reason));
            }
            // A transformation a cartridge runs (`model/transformations/`)
            // reports every refusal, one per line, as `element: reason`.
            Ok(Err(qed_cartridge_api::CartridgeError::Transformation(lines))) => {
                for line in lines.lines() {
                    let (element, reason) = line.split_once(": ").unwrap_or(("", line));
                    out.push(error(element, format!("Gen.{id}"), reason.to_string()));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Print diagnostics; `Rejected` if any is an error.
pub(super) fn report(
    diagnostics: &[Diagnostic],
    sources: &Sources<'_>,
    format: Format,
) -> Result<()> {
    let locations: Vec<_> = diagnostics.iter().map(|d| sources.locate(d)).collect();
    match format {
        Format::Text => print!("{}", report::text(diagnostics, &locations)),
        Format::Json => print!(
            "{}",
            contract::render(report::json(diagnostics, &locations))
        ),
        Format::Markdown => print!("{}", report::markdown(diagnostics, &locations)),
    }
    if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        return Err(Rejected.into());
    }
    Ok(())
}
