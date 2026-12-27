//! `qed lower` and `qed gen`: the platform model of a profile, and the files
//! its cartridges generate, held in memory.

use std::collections::BTreeMap;

use qed_cartridge_api::CartridgeError;
use qed_mda::Profile;
use qed_mda::profile::Command;
use qed_model::clock;
use qed_model::ir::{Diagnostic, Model, Severity};
use qed_model::psm::Platform;
use qed_model::tuml::{self, SourceMap};
use serde_json::Value;

use crate::contract::{Run, normalised};
use crate::found::{Asked, Found, unread_model};
use crate::gate::Tools;
use crate::report::Sources;
use crate::{Error, Result, Workspace, outside, unbounded};

/// Files by their path, `/` between directories.
pub type Files = BTreeMap<String, Vec<u8>>;

/// Runs the programs a profile names (`[commands]`, the command cartridges
/// of step 49). The library runs none itself.
pub trait Programs: Sync {
    /// The files the command `name` makes from `model`.
    fn run(&self, name: &str, command: &Command, model: &Model, profile: &Profile)
    -> Result<Files>;
}

/// Which gate refused a model before anything was generated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The text does not read, or the gate on the model.
    Model,
    /// The gate on the platform model.
    Platform,
}

/// A model that passed the gate, or why it did not, with its platform model
/// when the profile deploys one.
#[derive(Debug, Clone)]
pub struct Lowered {
    pub run: Run,
    pub found: Found,
    pub refused: Option<Refusal>,
    /// The model with the types it uses, as generators read it.
    pub model: Option<Model>,
    pub platform: Option<Platform>,
    /// The model's text, and where its elements are.
    text: String,
    map: Option<SourceMap>,
}

impl Lowered {
    /// Where to look for the elements of the model.
    pub fn sources(&self) -> Sources<'_> {
        Sources {
            model: Some((&self.run.file, &self.text)),
            patch: None,
            map: self.map.as_ref(),
        }
    }
}

/// Read a model and run the gate on it, with the types it uses (step 32a).
pub fn checked(ws: &Workspace, file: &str, tools: &Tools<'_>) -> Result<Lowered> {
    let mut out = Lowered {
        run: Run::new("lower", file),
        found: Found::default(),
        refused: None,
        model: None,
        platform: None,
        text: ws.text(file)?,
        map: None,
    };
    let text = &out.text;
    let (model, map) = if file.ends_with(".tuml") {
        let used = ws.used(file, text)?;
        clock::look();
        let (m, map) = match tuml::parse_located_with(text, &used) {
            Ok(m) => m,
            Err(first) => {
                let message = format!("{file}: {first}");
                return Err(unread_model(message, file, text, &used, tools.lexicon));
            }
        };
        (tuml::workspace::compose(&m, &used), Some(map))
    } else {
        let m = qed_model::canonical::from_str(text).map_err(Error::unread)?;
        (m, None)
    };
    clock::look();
    out.map = map;
    out.found = Found::gate(tools.model(&model)?, &out.sources());
    if out.found.no_error() {
        out.model = Some(model);
    } else {
        out.refused = Some(Refusal::Model);
    }
    Ok(out)
}

/// [`checked`], then the model lowered for a profile, and the platform gate
/// on the result.
pub fn lower(ws: &Workspace, file: &str, profile: &Profile, tools: &Tools<'_>) -> Result<Lowered> {
    let mut out = checked(ws, file, tools)?;
    let Some(model) = out.model.take() else {
        return Ok(out);
    };
    let model = qed_model::lowering::lower(&model);
    clock::look();
    let platform = qed_mda::lower(&model, profile).map_err(|e| Error::Refused {
        message: format!("{file}: {e}"),
        problems: refusals(
            e.problems
                .iter()
                .map(|p| (p.element.clone(), p.message.clone())),
            &format!("Lower.{}", profile.name),
            &out.sources(),
        ),
    })?;
    // The platform gate checks the result independently of the lowering:
    // a profile cannot weaken security by design without being stopped.
    let answer = tools.platform(&platform)?;
    let found = Found::gate(answer, &Sources::default());
    if !found.no_error() {
        out.found = found;
        out.refused = Some(Refusal::Platform);
        return Ok(out);
    }
    out.model = Some(model);
    out.platform = Some(platform);
    Ok(out)
}

/// What a generator refuses, as problems of the contract.
fn refusals(
    of: impl Iterator<Item = (String, String)>,
    rule: &str,
    sources: &Sources<'_>,
) -> Vec<Value> {
    let diagnostics = of.map(|(element, message)| Diagnostic {
        element,
        rule: rule.to_string(),
        severity: Severity::Error,
        message,
        hint: None,
    });
    let found = Found::located(diagnostics.collect(), Asked::Not, sources);
    normalised(crate::report::json(&found.diagnostics, &found.locations))
}

/// What `qed gen` makes.
#[derive(Debug, Clone)]
pub struct Generated {
    pub run: Run,
    pub found: Found,
    pub refused: Option<Refusal>,
    /// Texts without a maximum length, on a target that takes them.
    pub warnings: Vec<Diagnostic>,
    /// The name of the directory the command writes to by default.
    pub service: String,
    /// The files of each cartridge, in the profile's order, up to the first
    /// that fails.
    pub files: Vec<(String, Files)>,
    /// Why a cartridge failed.
    pub failed: Option<Error>,
}

/// `qed gen PROFILE --model FILE`: gate the model, lower it if the profile
/// deploys it, and run each cartridge. A self-hosting profile generates from
/// its own models (`file` is `None`), each without the gate.
pub fn generate(
    ws: &Workspace,
    profile: &Profile,
    file: Option<&str>,
    tools: &Tools<'_>,
) -> Result<Generated> {
    let mut out = Generated {
        run: Run::new("gen", file.unwrap_or_default()),
        found: Found::default(),
        refused: None,
        warnings: Vec::new(),
        service: String::new(),
        files: Vec::new(),
        failed: None,
    };
    let mut run = |id: &String, model: &Model, used: &[Model], lowered: Option<&Lowered>| {
        clock::look();
        let platform = lowered.and_then(|l| l.platform.as_ref());
        let sources = lowered.map(Lowered::sources).unwrap_or_default();
        match cartridge(ws, id, model, used, profile, platform, &sources, tools) {
            Ok(files) => {
                out.files.push((id.clone(), files));
                true
            }
            Err(e) => {
                out.failed = Some(e);
                false
            }
        }
    };
    if profile.output.is_some() {
        'models: for path in &profile.models {
            // Each model on its own, with the models it uses (step 32a).
            let text = ws.text(path)?;
            let used = ws.used(path, &text)?;
            let model = tuml::parse_with(&text, &used).map_err(|e| Error::unread_at(path, &e))?;
            for id in &profile.cartridges {
                if !run(id, &model, &used, None) {
                    break 'models;
                }
            }
        }
        return Ok(out);
    }
    let Some(file) = file else {
        return Err(Error::Misuse(format!(
            "profile `{}` generates from a domain model: name one",
            profile.name
        )));
    };
    // A target without a platform model (embedded firmware): the cartridges
    // work on the checked domain model alone.
    let lowered = match profile.deployment {
        None => checked(ws, file, tools)?,
        Some(_) => lower(ws, file, profile, tools)?,
    };
    if let Some(model) = &lowered.model {
        for id in &profile.cartridges {
            if !run(id, model, &[], Some(&lowered)) {
                break;
            }
        }
        out.warnings = unbounded::warnings(model, &profile.cartridges);
        out.service = match &lowered.platform {
            Some(p) => p.name.clone(),
            None => qed_cartridge_api::rust::snake(&model.name),
        };
    }
    out.found = lowered.found;
    out.refused = lowered.refused;
    Ok(out)
}

/// The files one cartridge generates from a model that passed the gate.
#[allow(clippy::too_many_arguments)]
pub fn cartridge(
    ws: &Workspace,
    id: &str,
    model: &Model,
    used: &[Model],
    p: &Profile,
    platform: Option<&Platform>,
    sources: &Sources<'_>,
    tools: &Tools<'_>,
) -> Result<Files> {
    if let Some(c) = p.commands.get(id) {
        if qed_codegen::find(id).is_some() {
            return Err(Error::Misuse(format!(
                "command `{id}` has the name of a cartridge of qed; give it another name"
            )));
        }
        let Some(programs) = tools.programs else {
            return Err(Error::Misuse(format!(
                "`{id}` of profile `{}` is a program, and the library runs none",
                p.name
            )));
        };
        let model = qed_model::lowering::lower(&tuml::workspace::compose(model, used));
        return programs.run(id, c, &model, p);
    }
    if p.outside.contains_key(id) {
        let model = qed_model::lowering::lower(&tuml::workspace::compose(model, used));
        return kept_outside(ws, id, &model, p, tools).map_err(|e| match e {
            outside::Failure::Failed(e) => e,
            outside::Failure::Refused(all) => {
                let lines: Vec<String> = all.iter().map(|(e, r)| format!("{e}: {r}")).collect();
                Error::Refused {
                    message: format!("cartridge `{id}`: {}", lines.join("\n")),
                    problems: refusals(all.into_iter(), &format!("Gen.{id}"), sources),
                }
            }
        });
    }
    let cartridge =
        qed_codegen::find(id).ok_or_else(|| Error::Misuse(format!("unknown cartridge `{id}`")))?;
    let mut out = qed_cartridge_api::Emitter::default();
    let model = &qed_model::lowering::lower(model);
    cartridge
        .run(
            &qed_cartridge_api::Input {
                used,
                model,
                profile: &p.name,
                platform,
                cartridges: &p.cartridges,
                settings: Some(p),
            },
            &mut out,
        )
        .map_err(|e| Error::Refused {
            message: format!("cartridge `{id}`: {e}"),
            problems: refusals(
                cartridge_refusals(&e).into_iter(),
                &format!("Gen.{id}"),
                sources,
            ),
        })?;
    Ok(out
        .files()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone().into_bytes()))
        .collect())
}

/// The longest an outside cartridge may take, when the caller sets no
/// limit: a grammar can be written that tries for ever.
const OUTSIDE: std::time::Duration = std::time::Duration::from_secs(300);

/// The files of a cartridge written in qed and kept outside it, from a
/// lowered model; checked first, so a part that is wrong is told whatever
/// the model is.
pub fn kept_outside(
    ws: &Workspace,
    id: &str,
    model: &Model,
    p: &Profile,
    tools: &Tools<'_>,
) -> std::result::Result<Files, outside::Failure> {
    if qed_codegen::find(id).is_some() {
        return Err(Error::Misuse(format!(
            "outside cartridge `{id}` has the name of a cartridge of qed; give it another name"
        ))
        .into());
    }
    limited(id, || {
        let loaded = outside::load(ws, p, id, tools)?;
        loaded.run(&outside::Input { model, profile: p })
    })
}

/// `work` under the caller's limit, or else under qed's own.
fn limited<T>(
    id: &str,
    work: impl FnOnce() -> std::result::Result<T, outside::Failure>,
) -> std::result::Result<T, outside::Failure> {
    if clock::current().is_some() {
        return work();
    }
    let limit = clock::Limit::of(Some(OUTSIDE));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        clock::under(Some(limit), work)
    }));
    match done {
        Ok(done) => done,
        Err(e) if e.is::<clock::Stopped>() => Err(Error::Misuse(format!(
            "outside cartridge `{id}` took more than {} seconds",
            OUTSIDE.as_secs()
        ))
        .into()),
        Err(e) => std::panic::resume_unwind(e),
    }
}

/// What a cartridge refuses: each element with the reason.
pub(crate) fn cartridge_refusals(e: &CartridgeError) -> Vec<(String, String)> {
    match e {
        CartridgeError::Unsupported { element, reason } => {
            vec![(element.clone(), reason.clone())]
        }
        // A transformation a cartridge runs (`model/transformations/`)
        // reports every refusal, one per line, as `element: reason`.
        CartridgeError::Transformation(lines) => lines
            .lines()
            .map(|line| {
                let (element, reason) = line.split_once(": ").unwrap_or(("", line));
                (element.to_string(), reason.to_string())
            })
            .collect(),
        other => vec![(String::new(), other.to_string())],
    }
}
