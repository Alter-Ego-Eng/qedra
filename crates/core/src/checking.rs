//! `qed check`: the gate on a model or on models together, with the
//! preferences of the model and what profiles refuse.

use qed_mda::Profile;
use qed_model::ir::{Diagnostic, Model, Severity};
use qed_model::tuml::{self, SourceMap};
use qed_model::{canonical, clock};

use crate::contract::Run;
use crate::found::{Asked, Found, Unread};
use crate::gate::{Question, Tools, canonical_text};
use crate::generating::{self, cartridge_refusals};
use crate::preferences::{self, Evaluation};
use crate::report::{Format, Location, Sources};
use crate::{Error, Result, Workspace, outside, transformations, unbounded};

/// What `check` found.
#[derive(Debug, Clone)]
pub struct Checked {
    pub run: Run,
    pub found: Found,
    /// Each preference on each instance, once the model passes.
    pub evaluations: Vec<Evaluation>,
    /// What passes, in a sentence, for a text or a set of models that is
    /// not one model.
    pub note: Option<String>,
    /// The model as read, for the hints of the text form.
    read: Option<(String, Model, SourceMap)>,
}

impl Checked {
    fn new(run: Run, found: Found) -> Checked {
        Checked {
            run,
            found,
            evaluations: Vec::new(),
            note: None,
            read: None,
        }
    }

    /// The result as `qed check` prints it.
    pub fn render(&self, format: Format, tools: &Tools<'_>) -> String {
        if let (Asked::Not, Some(note), true) =
            (self.found.asked, &self.note, format != Format::Json)
        {
            return format!("{note}\n");
        }
        let mut out = self.found.render(format, &self.run, tools.lexicon);
        if format == Format::Text {
            if let Some(note) = &self.note {
                out = self.found.without_verdict(out);
                if self.found.passes() {
                    out += note;
                    out.push('\n');
                }
            }
            out += &preferences::text(&self.evaluations);
            out += &self.hints(tools);
        }
        out
    }

    /// Hints (step 29c): shorter canonical phrases, and likely duplicates
    /// (step 37b); never errors.
    fn hints(&self, tools: &Tools<'_>) -> String {
        let Some((text, model, map)) = &self.read else {
            return String::new();
        };
        let file = &self.run.file;
        let mut out = String::new();
        for h in tuml::hints(text, false) {
            out += &format!(
                "{file}:{}:{}: hint: {}\n",
                h.pos.line,
                h.pos.column,
                h.message()
            );
        }
        for d in qed_model::duplicates::find(model, tools.lexicon) {
            let pos = map.get(&d.element);
            out += &format!(
                "{file}:{}:{}: hint: {}\n",
                pos.map_or(1, |p| p.line),
                pos.map_or(1, |p| p.column),
                d.message
            );
        }
        out
    }
}

/// `qed check FILE`: a model (`.tuml` or IR JSON), a platform model
/// (`.psm.json`), a target model or a transformation. Each profile comes
/// with the name its diagnostics carry.
pub fn check(
    ws: &Workspace,
    file: &str,
    profiles: &[(String, Profile)],
    tools: &Tools<'_>,
) -> Result<Checked> {
    let run = Run::new("check", file);
    let text = ws.text(file)?;
    let unread = |e: serde_json::Error| Error::unread(e.to_string());
    let target = |target: &qed_model::target::Target| -> Result<Checked> {
        let found = Found::gate(tools.target(target)?, &Sources::default());
        Ok(Checked::new(run.clone(), found))
    };
    if file.ends_with(".psm.json") {
        let platform = canonical::from_str(&text).map_err(unread)?;
        let found = Found::gate(tools.platform(&platform)?, &Sources::default());
        return Ok(Checked::new(run, found));
    }
    if file.ends_with(".target.json") {
        return target(&canonical::from_str(&text).map_err(unread)?);
    }
    if !file.ends_with(".tuml") {
        let model = canonical::from_str(&text).map_err(unread)?;
        let found = Found::gate(tools.model(&model)?, &Sources::default());
        return Ok(Checked::new(run, found));
    }
    if tuml::target::is_target(&text) {
        return target(&tuml::target::parse(&text).map_err(|e| Error::unread_at(file, &e))?);
    }
    if tuml::transformation::is_transformation(&text) {
        let name = transformations::check(ws, file, &text)?;
        // Read and checked by qed itself: the Lean gate is not asked.
        let mut checked = Checked::new(run, Found::default());
        checked.note = Some(format!("qed: the transformation {name} is well formed"));
        return Ok(checked);
    }
    let Read {
        model,
        map,
        used,
        composed,
        asked,
        mut diagnostics,
    } = match read(ws, file, &text, tools)? {
        Ok(read) => read,
        Err(found) => return Ok(Checked::new(run, found)),
    };
    let sources = Sources {
        model: Some((file, &text)),
        patch: None,
        map: Some(&map),
    };
    for (name, p) in profiles {
        clock::look();
        diagnostics.extend(profile_diagnostics(ws, &model, &used, name, p, tools)?);
    }
    // Preferences on instances (step 49), once the model passes.
    let evaluations = if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        Vec::new()
    } else {
        let models: Vec<&Model> = std::iter::once(&model).chain(used.iter()).collect();
        preferences::evaluate(&composed, &models, tools)?
    };
    let mut checked = Checked::new(run, Found::located(diagnostics, asked, &sources));
    if !evaluations.is_empty() {
        let list = serde_json::to_value(&evaluations).map_err(|e| Error::Fault(e.to_string()))?;
        checked.run.set("evaluations", list);
    }
    checked.evaluations = evaluations;
    checked.read = Some((text, model, map));
    Ok(checked)
}

/// A model read, with those it uses, and what the gate says of them.
struct Read {
    model: Model,
    map: SourceMap,
    used: Vec<Model>,
    /// The model with the types and the preferences it uses.
    composed: Model,
    asked: Asked,
    diagnostics: Vec<Diagnostic>,
}

/// Read a model and ask the gate; or every problem reading it.
fn read(
    ws: &Workspace,
    file: &str,
    text: &str,
    tools: &Tools<'_>,
) -> Result<std::result::Result<Read, Found>> {
    // Every problem at once: all syntax errors (the parser resumes at the
    // next declaration), or else every name that does not resolve.
    let used = ws.used(file, text)?;
    clock::look();
    let (model, map) = match tuml::parse_all_with(text, &used) {
        Ok(m) => m,
        Err(problems) => {
            return Ok(Err(Found::unread(Unread::of_model(problems, file, text))));
        }
    };
    // The gate reads the model with the types it uses (step 32a).
    tuml::workspace::forward_declarations_hold(&model, &used)
        .map_err(|e| Error::unread(format!("{file}: {e}")))?;
    let composed = tuml::workspace::compose(&model, &used);
    clock::look();
    let answer = tools.model(&composed)?;
    Ok(Ok(Read {
        asked: Asked::of(&answer),
        diagnostics: answer.unwrap_or_default(),
        model,
        map,
        used,
        composed,
    }))
}

/// What the gate says of a model.
pub(crate) enum Gated {
    /// Its text does not read.
    Unread(Found),
    /// The model with what it uses.
    Asked(Found, Box<Model>),
}

/// The gate on a model alone (`.tuml` or IR JSON), for what works on one it
/// passes.
pub(crate) fn gated(ws: &Workspace, file: &str, tools: &Tools<'_>) -> Result<Gated> {
    let text = ws.text(file)?;
    if !file.ends_with(".tuml") {
        let model: Model = canonical::from_str(&text).map_err(|e| Error::unread(e.to_string()))?;
        let found = Found::gate(tools.model(&model)?, &Sources::default());
        return Ok(Gated::Asked(found, Box::new(model)));
    }
    if tuml::target::is_target(&text) || tuml::transformation::is_transformation(&text) {
        return Err(Error::Misuse(format!("{file} is not a model of classes")));
    }
    Ok(match read(ws, file, &text, tools)? {
        Err(found) => Gated::Unread(found),
        Ok(r) => {
            let sources = Sources {
                model: Some((file, &text)),
                patch: None,
                map: Some(&r.map),
            };
            let found = Found::located(r.diagnostics, r.asked, &sources);
            Gated::Asked(found, Box::new(r.composed))
        }
    })
}

/// `qed check DIR`: each of these models (those of the modules of one
/// codebase or system) through the gate, then the assembly gate on them
/// together: `uses` names a model of the assembly, names are unique, and
/// models that depend on each other in a cycle are reported. `name` is
/// what the result calls them.
pub fn check_together(
    ws: &Workspace,
    name: &str,
    files: &[String],
    profiles: &[(String, Profile)],
    tools: &Tools<'_>,
) -> Result<Checked> {
    let mut out = Found::default();
    let mut models: Vec<(&String, String, Model)> = Vec::new();
    for path in files {
        clock::look();
        let text = ws.text(path)?;
        if tuml::target::is_target(&text) || tuml::transformation::is_transformation(&text) {
            continue;
        }
        let used = ws.used(path, &text)?;
        let (model, map) = match tuml::parse_all_with(&text, &used) {
            Ok(m) => m,
            Err(problems) => {
                out.unread.push(Unread::of_model(problems, path, &text));
                continue;
            }
        };
        let sources = Sources {
            model: Some((path, &text)),
            patch: None,
            map: Some(&map),
        };
        tuml::workspace::forward_declarations_hold(&model, &used)
            .map_err(|e| Error::unread(format!("{path}: {e}")))?;
        let answer = tools.model(&tuml::workspace::compose(&model, &used))?;
        out.asked = Asked::of(&answer);
        let mut found = answer.unwrap_or_default();
        for (name, p) in profiles {
            found.extend(profile_diagnostics(ws, &model, &used, name, p, tools)?);
        }
        out.locations
            .extend(found.iter().map(|d| sources.locate(d)));
        out.diagnostics.extend(found);
        models.push((path, text, model));
    }
    let mut json = models
        .iter()
        .map(|(_, _, m)| canonical_text(m))
        .collect::<Result<Vec<_>>>()?;
    // A model that qed brings is a part of the assembly that uses it.
    let mut brought: Vec<&str> = models
        .iter()
        .flat_map(|(_, _, m)| m.uses.iter().map(String::as_str))
        .filter(|u| !models.iter().any(|(_, _, m)| m.name == *u))
        .collect();
    brought.sort_unstable();
    brought.dedup();
    for text in brought.into_iter().filter_map(tuml::workspace::shipped) {
        json.push(canonical_text(&tuml::parse(text).map_err(Error::unread)?)?);
    }
    let answer = tools.ask(Question::Assembly, &format!("[{}]", json.join(",")))?;
    out.asked = Asked::of(&answer);
    let assembly: Vec<Diagnostic> = answer.unwrap_or_default();
    for d in &assembly {
        // An assembly diagnostic names a model: point at its header.
        let at = models.iter().find(|(_, _, m)| m.name == d.element);
        out.locations.push(at.map(|(path, text, _)| Location {
            file: (*path).clone(),
            line: 1,
            column: 7,
            source: text.lines().next().unwrap_or("").to_string(),
        }));
    }
    out.diagnostics.extend(assembly);
    let note = format!("qed: {} models pass the gate together", models.len());
    let mut checked = Checked::new(Run::new("check", name), out);
    checked.note = Some(note);
    Ok(checked)
}

/// What a profile, called `name`, refuses in a model, as diagnostics: the
/// lowering, the platform gate, and each cartridge (rule
/// `Gen.<cartridge>`), so one report holds every problem. Cartridges also
/// run when the Lean gate rejects the model (a cartridge that fails on such
/// a model is skipped).
pub fn profile_diagnostics(
    ws: &Workspace,
    model: &Model,
    used: &[Model],
    name: &str,
    p: &Profile,
    tools: &Tools<'_>,
) -> Result<Vec<Diagnostic>> {
    let whole = model;
    let composed = tuml::workspace::compose(model, used);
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
                out.extend(tools.platform(&platform)?.unwrap_or_default());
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
        if p.outside.contains_key(id) {
            let composed = qed_model::lowering::lower(&composed);
            match generating::kept_outside(ws, id, &composed, p, tools) {
                Ok(_) => {}
                Err(outside::Failure::Refused(all)) => {
                    for (element, reason) in all {
                        out.push(error(&element, format!("Gen.{id}"), reason));
                    }
                }
                // A part of the cartridge is wrong: said at its own place.
                Err(outside::Failure::Failed(e)) => {
                    for p in outside::as_problems(&e) {
                        if p["severity"] == "error" {
                            let at = p["location"]["file"].as_str().unwrap_or(id);
                            let rule = p["rule"].as_str().unwrap_or("Read").to_string();
                            out.push(error(at, rule, outside::told(&p)));
                        }
                    }
                }
            }
            continue;
        }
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
            Ok(Err(
                e @ (qed_cartridge_api::CartridgeError::Unsupported { .. }
                | qed_cartridge_api::CartridgeError::Transformation(_)),
            )) => {
                for (element, reason) in cartridge_refusals(&e) {
                    out.push(error(&element, format!("Gen.{id}"), reason));
                }
            }
            // Stopped at the time limit: no fault of the cartridge.
            Err(p) if p.is::<clock::Stopped>() => std::panic::resume_unwind(p),
            _ => {}
        }
    }
    Ok(crate::nested::told(whole, out))
}
