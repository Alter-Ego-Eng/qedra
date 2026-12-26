//! `qed parse`, `qed fmt`, `qed ir lower`, `qed context` and `qed render`:
//! what needs only the text of a model, and no gate.

use qed_model::ir::Model;
use qed_model::target::Target;
use qed_model::transformation::Transformation;
use qed_model::{canonical, clock, tuml};

use crate::contract::Run;
use crate::found::{Found, Unread, unread_model};
use crate::gate::{Tools, canonical_text};
use crate::{Error, Result, Workspace, limits};

/// What a `.tuml` text may be.
#[derive(Debug, Clone)]
pub enum Content {
    Model(Box<Model>),
    Target(Box<Target>),
    Transformation(Box<Transformation>),
}

impl Content {
    /// Its canonical JSON, as `qed parse` prints it.
    pub fn canonical(&self) -> Result<String> {
        match self {
            Content::Model(m) => canonical_text(m),
            Content::Target(t) => canonical_text(t),
            Content::Transformation(t) => canonical_text(t),
        }
    }

    fn value(&self) -> Result<serde_json::Value> {
        match self {
            Content::Model(m) => serde_json::to_value(m),
            Content::Target(t) => serde_json::to_value(t),
            Content::Transformation(t) => serde_json::to_value(t),
        }
        .map_err(|e| Error::Fault(e.to_string()))
    }
}

/// What `parse` gives.
#[derive(Debug, Clone)]
pub struct Parsed {
    pub run: Run,
    /// The problems reading the text; the gate is not asked.
    pub found: Found,
    /// What the text says, when it reads.
    pub content: Option<Content>,
}

/// The text of that name read, or its first problem.
pub fn read(ws: &Workspace, file: &str) -> Result<Content> {
    let text = ws.text(file)?;
    match special(file, &text)? {
        Some(content) => Ok(content),
        None => {
            let used = ws.used(file, &text)?;
            clock::look();
            let model = tuml::parse_with(&text, &used).map_err(|e| Error::unread_at(file, &e))?;
            Ok(Content::Model(Box::new(model)))
        }
    }
}

/// The text read as a target model or as a transformation, if it is one.
fn special(file: &str, text: &str) -> Result<Option<Content>> {
    if tuml::target::is_target(text) {
        let t = tuml::target::parse(text).map_err(|e| Error::unread_at(file, &e))?;
        return Ok(Some(Content::Target(Box::new(t))));
    }
    if tuml::transformation::is_transformation(text) {
        let t = tuml::transformation::parse_all(text).map_err(|e| Error::unread_all(file, &e))?;
        return Ok(Some(Content::Transformation(Box::new(t))));
    }
    Ok(None)
}

/// `qed parse FILE`: the text read, or every problem reading it.
pub fn parse(ws: &Workspace, file: &str) -> Result<Parsed> {
    let text = ws.text(file)?;
    let mut run = Run::new("parse", file);
    let content = if let Some(content) = special(file, &text)? {
        content
    } else {
        let used = ws.used(file, &text)?;
        clock::look();
        match tuml::parse_all_with(&text, &used) {
            Ok((m, _)) => Content::Model(Box::new(m)),
            Err(problems) => {
                return Ok(Parsed {
                    run,
                    found: Found::unread(Unread::of_model(problems, file, &text)),
                    content: None,
                });
            }
        }
    };
    run.set("model", content.value()?);
    Ok(Parsed {
        run,
        found: Found::default(),
        content: Some(content),
    })
}

/// `qed fmt FILE`: the canonical layout, keeping accepted phrases as
/// written; with `canonical`, the canonical phrases too (step 29d).
pub fn format(ws: &Workspace, file: &str, canonical: bool, tools: &Tools<'_>) -> Result<String> {
    let text = ws.text(file)?;
    match special(file, &text)? {
        Some(Content::Target(t)) => return Ok(tuml::target::print(&t)),
        Some(Content::Transformation(t)) => return Ok(tuml::transformation::print(&t)),
        _ => {}
    }
    let used = ws.used(file, &text)?;
    clock::look();
    let unread = |e: String| {
        let message = format!("{file}: {e}");
        unread_model(message, file, &text, &used, tools.lexicon)
    };
    if canonical {
        let model = tuml::parse_with(&text, &used).map_err(|e| unread(e.to_string()))?;
        tuml::print(&model).map_err(|e| Error::unread(format!("{file}: {e}")))
    } else {
        tuml::format_with(&text, &used).map_err(unread)
    }
}

/// `qed ir lower FILE`: the lowered model ([`qed_model::lowering::lower`]),
/// so that a tool reads the values the gate checks (step 49: ink) instead
/// of mirroring the lowering.
pub fn lower(ws: &Workspace, file: &str) -> Result<Model> {
    let model = ws.model(file)?;
    limits::growth(&model)?;
    Ok(qed_model::lowering::lower(&model))
}

/// The level of detail of a model's text.
pub fn detail(level: &str) -> Result<tuml::Detail> {
    match level {
        "structure" => Ok(tuml::Detail::Structure),
        "summary" => Ok(tuml::Detail::Summary),
        "full" => Ok(tuml::Detail::Full),
        other => Err(Error::Misuse(format!(
            "unknown detail level {other:?}: use structure, summary or full"
        ))),
    }
}

/// `qed context FILE --detail LEVEL`: the model as an LLM should read it.
pub fn context(ws: &Workspace, file: &str, detail: tuml::Detail) -> Result<String> {
    tuml::print_with(&ws.model(file)?, detail).map_err(|e| Error::unread(e.to_string()))
}

/// `qed render FILE`: the documentation page of a model, in Markdown.
pub fn render(ws: &Workspace, file: &str) -> Result<String> {
    let page = qed_review::document(&ws.model(file)?).map_err(|e| Error::unread(e.to_string()))?;
    Ok(format!("{page}\n"))
}

/// Canonical form of an IR file: a platform model for `*.psm.json`, a target
/// model for `*.target.json`, a domain model otherwise.
pub fn canonical_ir(file: &str, text: &str) -> Result<String> {
    if file.ends_with(".psm.json") {
        canonical::reformat::<qed_model::psm::Platform>(text)
    } else if file.ends_with(".target.json") {
        canonical::reformat::<Target>(text)
    } else {
        canonical::reformat::<Model>(text)
    }
    .map_err(|e| Error::unread(e.to_string()))
}
