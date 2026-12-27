//! `qed apply`: a patch on a model, or a move between two; the texts they
//! would leave, given only when the grammar and the gate accept the result.

use qed_model::ir::Model;
use qed_model::library::Conflict;
use qed_model::merging::Takes;
use qed_model::patches::Refusal;
use qed_model::tuml::{self, moving, original, patch_json};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::conflicts;
use crate::contract::Run;
use crate::found::{Asked, Found, Unread};
use crate::gate::Tools;
use crate::report::{self, Format, Sources};
use crate::{Error, Result, Workspace, merging};
use qed_model::clock;

/// A correction made to a patch before it was applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correction {
    pub title: String,
    pub line: u32,
    pub column: u32,
}

/// What was noted before the patch was applied, also when it is refused.
#[derive(Debug, Clone, Default)]
pub struct Notes {
    /// The model the patch creates, since there is no text of that name.
    pub creates: Option<String>,
    pub corrections: Vec<Correction>,
}

/// Declarations moved to another model.
#[derive(Debug, Clone)]
pub struct Moved {
    pub names: Vec<String>,
    pub to: String,
    /// The text of the model they go to, and whether it is new.
    pub file: String,
    pub created: bool,
}

/// What `apply` gives.
#[derive(Debug, Clone)]
pub struct Applied {
    pub run: Run,
    pub found: Found,
    /// The texts as the patch leaves them, by name, the model's first; none
    /// when the patch is refused.
    pub texts: Vec<(String, String)>,
    pub model: Option<Model>,
    /// The review page of the change, when it was asked for.
    pub page: Option<String>,
    /// For a patch that moves declarations.
    pub moved: Option<Moved>,
    /// What the patch would undo of the changes made since it was written.
    pub conflicts: Vec<Conflict>,
    /// The patch with what it was written against, once it reads.
    pub patch: Option<String>,
    /// The answer that says no, when it is one and not a patch.
    pub refusal: Option<Refusal>,
}

impl Applied {
    /// The contract's object: `text` and `model` as the patch leaves them.
    pub fn render(&self, format: Format, tools: &Tools<'_>) -> String {
        let mut out = self.found.render(format, &self.run, tools.lexicon);
        if format != Format::Json {
            out += &conflicts::sides(&self.conflicts, format, conflicts::Of::Patch);
        }
        out
    }

    fn accept(&mut self, texts: Vec<(String, String)>, model: Model) -> Result<()> {
        self.run.set("text", json!(texts[0].1));
        let value = serde_json::to_value(&model).map_err(|e| Error::Fault(e.to_string()))?;
        self.run.set("model", value);
        if texts.len() > 1 {
            let all: serde_json::Map<_, _> =
                texts.iter().map(|(n, t)| (n.clone(), json!(t))).collect();
            self.run.set("texts", all.into());
        }
        self.texts = texts;
        self.model = Some(model);
        Ok(())
    }
}

/// What `apply` is asked, besides the patch.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Correct first what has one plausible correction.
    pub fix: bool,
    /// Make the review page too.
    pub review: bool,
    /// The model as the author of the patch had read it; none: as the patch
    /// says (`Written against:`), or not known.
    pub base: Option<String>,
}

/// Apply the patch in `patch_text`, called `patch_file`, to a model. Nothing
/// is written: the texts are in the result. A patch written as JSON is
/// applied in words, and its problems are told by their place in the JSON.
pub fn apply(
    ws: &Workspace,
    model_file: &str,
    (patch_file, patch_text): (&str, &str),
    options: Options,
    tools: &Tools<'_>,
    notes: &mut Notes,
) -> Result<Applied> {
    let written = match patch_json::read(patch_text) {
        Ok(w) => w,
        Err(e) => {
            let mut out = nothing(model_file, &[]);
            out.found = Found::unread(Unread {
                problems: vec![e],
                model: (model_file.to_string(), String::new()),
                patch: Some((patch_file.to_string(), patch_text.to_string())),
                places: None,
            });
            return Ok(out);
        }
    };
    let Some(places) = &written.places else {
        // In words from here on: a refusal may have come as JSON.
        let patch = (patch_file, written.text.as_str());
        return apply_text(ws, model_file, patch, options, tools, notes);
    };
    let patch = (patch_file, written.text.as_str());
    let result = apply_text(ws, model_file, patch, options, tools, notes);
    for c in &mut notes.corrections {
        let (at, line, column) = report::placed(places, "", c.line, c.column);
        (c.line, c.column) = (line, column);
        c.title = format!("{}: {}", at.trim_start_matches('#'), c.title);
    }
    let mut out = result?;
    out.run.set("corrections", json!(notes.corrections));
    out.found.place_in(patch_file, places);
    Ok(out)
}

/// The result of a patch before anything is found.
fn nothing(model_file: &str, corrections: &[Correction]) -> Applied {
    let mut run = Run::new("apply", model_file);
    run.set("applied", json!(false));
    run.set("corrections", json!(corrections));
    run.set("conflicts", json!([]));
    Applied {
        run,
        found: Found::default(),
        texts: Vec::new(),
        model: None,
        page: None,
        moved: None,
        conflicts: Vec::new(),
        patch: None,
        refusal: None,
    }
}

fn apply_text(
    ws: &Workspace,
    model_file: &str,
    (patch_file, patch_text): (&str, &str),
    options: Options,
    tools: &Tools<'_>,
    notes: &mut Notes,
) -> Result<Applied> {
    let mut patch_text = patch_text.to_string();
    if let Some(Ok(refusal)) = tuml::reply::refusal(&patch_text) {
        return says_no(ws, model_file, (patch_file, patch_text), refusal);
    }
    let model_text = match ws.text_if_any(model_file)? {
        Some(text) => text,
        None => {
            let (name, text) = new_model(model_file, &patch_text)?;
            notes.creates = Some(name);
            text
        }
    };
    if options.fix {
        // Its author's words are names of the model as they had read it.
        let recorded = original::as_read(&model_text, &patch_text).ok().flatten();
        let read = options.base.as_ref().or(recorded.as_ref());
        let read = read.unwrap_or(&model_text);
        let (fixed, applied) = tuml::fix::auto_patch(read, &patch_text);
        notes.corrections = applied
            .iter()
            .map(|f| Correction {
                title: f.title.clone(),
                line: f.pos.line,
                column: f.pos.column,
            })
            .collect();
        patch_text = fixed;
    }
    let mut out = nothing(model_file, &notes.corrections);
    if let Ok(Some(mv)) = moving::of_patch(&patch_text) {
        return apply_move(ws, model_file, &model_text, mv, out, tools);
    }
    // What the patch was written against: what it says, or the base given.
    let known = options.base.is_some() || original::is_recorded(&patch_text);
    let base = options.base.as_deref().unwrap_or(&model_text);
    out.patch = record(ws, model_file, base, &patch_text).ok();
    if let Some(recorded) = out.patch.as_ref().filter(|_| known) {
        let since = original::changed_since(&model_text, recorded).unwrap_or_default();
        if !since.is_empty() {
            let read = match &options.base {
                Some(base) => Some(base.clone()),
                None => original::as_read(&model_text, recorded).ok().flatten(),
            };
            let texts = (
                model_file,
                model_text.as_str(),
                patch_file,
                patch_text.as_str(),
            );
            return apply_since(ws, texts, read, &since, options.review, out, tools);
        }
    }
    let used = used_with_patch(ws, model_file, &model_text, &patch_text)?;
    clock::look();
    let (model, map) = match tuml::apply_all_with(&model_text, &patch_text, &used) {
        Ok(m) => m,
        Err(problems) => {
            out.found = Found::unread(Unread {
                problems,
                model: (model_file.to_string(), model_text),
                patch: Some((patch_file.to_string(), patch_text)),
                places: None,
            });
            return Ok(out);
        }
    };
    tuml::workspace::forward_declarations_hold(&model, &used)
        .map_err(|e| Error::unread(format!("{model_file}: {e}")))?;
    clock::look();
    let answer = tools.model(&tuml::workspace::compose(&model, &used))?;
    let sources = Sources {
        model: Some((model_file, &model_text)),
        patch: Some((patch_file, &patch_text)),
        map: Some(&map),
    };
    out.found = Found::gate(answer, &sources);
    if !out.found.no_error() {
        return Ok(out);
    }
    // A sentence may nest deeper than the printer writes: as for `fmt`, a
    // problem of the text.
    let text =
        tuml::splice_with(&model_text, Some(&patch_text), &model, &used).map_err(Error::unread)?;
    // The patch may use a model more, which declares what it takes away here.
    let used_before = match ws.exists(model_file) {
        true => ws.used(model_file, &model_text)?,
        false => Vec::new(),
    };
    let before = tuml::parse_with(&model_text, &used_before)
        .map_err(|e| Error::unread(format!("{model_file}: {e}")))?;
    if !known && let Ok(patch) = tuml::syntax::reading::syntax(&patch_text) {
        let texts = (patch_file, patch_text.as_str());
        for (d, at) in conflicts::unrecorded(&patch, (&before, &model), texts)? {
            out.found.diagnostics.push(d);
            out.found.locations.push(at);
        }
    }
    if options.review {
        let page = qed_review::with_rewordings(
            &qed_review::review(&before, &model).map_err(Error::unread)?,
            &tuml::reworded_with(&model_text, &text, &used),
        );
        out.page = Some(format!("{page}\n"));
    }
    out.accept(vec![(model_file.to_string(), text)], model)?;
    out.run.set("patch", json!(out.patch));
    Ok(out)
}

/// What applying an answer that says no gives (step 63b): nothing is
/// applied, and the one problem says what the text is. The refusal is an
/// object of the result, so that a program need not read the message.
fn says_no(
    ws: &Workspace,
    model_file: &str,
    (patch_file, text): (&str, String),
    refusal: Refusal,
) -> Result<Applied> {
    let mut run = Run::new("apply", model_file);
    run.set("applied", json!(false));
    run.set("corrections", json!([]));
    run.set("conflicts", json!([]));
    run.set("refusal", json!(refusal));
    let model_text = ws.text_if_any(model_file)?.unwrap_or_default();
    Ok(Applied {
        run,
        found: Found::unread(Unread {
            problems: tuml::patch_problems(&text),
            model: (model_file.to_string(), model_text),
            patch: Some((patch_file.to_string(), text)),
            places: None,
        }),
        texts: Vec::new(),
        model: None,
        page: None,
        moved: None,
        conflicts: Vec::new(),
        patch: None,
        refusal: Some(refusal),
    })
}

/// A patch whose elements have changed since it was written: what it makes of
/// the model its author had read, merged with what the model has become.
/// What cannot be merged so is a conflict, and nothing is applied.
fn apply_since(
    ws: &Workspace,
    (model_file, model_text, patch_file, patch_text): (&str, &str, &str, &str),
    read: Option<String>,
    since: &[original::Since],
    review: bool,
    mut out: Applied,
    tools: &Tools<'_>,
) -> Result<Applied> {
    let merged = read.and_then(|base| {
        let used = used_with_patch(ws, model_file, &base, patch_text).ok()?;
        let (yours, _) = tuml::apply_all_with(&base, patch_text, &used).ok()?;
        let yours = tuml::splice_with(&base, Some(patch_text), &yours, &used).ok()?;
        merging::merge(
            ws,
            model_file,
            [&base, &yours, model_text],
            &Takes::new(),
            tools,
        )
        .ok()
    });
    let places: Vec<_> = since.iter().map(|s| s.pos).collect();
    let Some(merged) = merged else {
        let since: Vec<_> = since.iter().filter(|s| !s.relied).cloned().collect();
        out.conflicts = conflicts::of_since(&since);
        out.found = conflicts::found(&out.conflicts, &places, (patch_file, patch_text));
        out.run.set("conflicts", json!(out.conflicts));
        return Ok(out);
    };
    out.run.set("notes", json!(merged.notes));
    out.run.set("conflicts", json!(merged.conflicts));
    out.conflicts = merged.conflicts;
    let Some(model) = merged.model else {
        out.found = merged.found;
        if out.conflicts.iter().any(|c| c.changes.is_empty()) {
            // Where the patch names the element, or what it is a part of.
            let at: Vec<_> = out
                .conflicts
                .iter()
                .map(|c| {
                    let of = |s: &&original::Since| c.element.starts_with(&s.element);
                    since.iter().find(of).map_or(places[0], |s| s.pos)
                })
                .collect();
            out.found = conflicts::found(&out.conflicts, &at, (patch_file, patch_text));
        }
        return Ok(out);
    };
    out.found = merged.found;
    if review {
        let used = ws.used(model_file, model_text)?;
        let before = tuml::parse_with(model_text, &used)
            .map_err(|e| Error::unread(format!("{model_file}: {e}")))?;
        let page = qed_review::review(&before, &model).map_err(Error::unread)?;
        out.page = Some(format!("{page}\n"));
    }
    out.accept(vec![(model_file.to_string(), merged.text)], model)?;
    out.run.set("patch", json!(out.patch));
    Ok(out)
}

/// A patch that moves declarations to another model (step 32b): the texts
/// of both models, or of neither, once each passes the gate.
fn apply_move(
    ws: &Workspace,
    model_file: &str,
    model_text: &str,
    mv: moving::Move,
    mut out: Applied,
    tools: &Tools<'_>,
) -> Result<Applied> {
    use tuml::workspace::compose;
    let directory = ws.models_beside(model_file);
    let file = std::path::Path::new(model_file);
    let moved = moving::apply_among(&directory, file, model_text, &mv).map_err(|e| {
        Error::unread(format!(
            "the move cannot be applied; {model_file} is unchanged: {e}"
        ))
    })?;
    let target_file = crate::workspace::name_of(&moved.target_file);
    let answer = tools.model(&compose(&moved.source, &moved.source_used))?;
    let asked = Asked::of(&answer);
    let mut diagnostics = answer.unwrap_or_default();
    let other = tools.model(&compose(&moved.target, &moved.target_used))?;
    diagnostics.extend(other.unwrap_or_default());
    out.found = Found::located(diagnostics, asked, &Sources::default());
    let target_name = target_file.trim_start_matches("./").to_string();
    out.moved = Some(Moved {
        names: mv.names,
        to: mv.to,
        file: target_file,
        created: moved.created,
    });
    if out.found.no_error() {
        let texts = vec![
            (model_file.to_string(), moved.source_text),
            (target_name, moved.target_text),
        ];
        out.accept(texts, moved.source)?;
    }
    Ok(out)
}

/// The model a patch creates, and the text it starts from: the empty model
/// the patch names, at the patch's version. The text must be named after
/// the model (`Profile` in `profile.tuml`), so a mistyped path never creates
/// a model.
fn new_model(model_file: &str, patch_text: &str) -> Result<(String, String)> {
    let header = patch_text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let named = header
        .strip_prefix("Patch for ")
        .and_then(|rest| rest.split_once(", version "))
        .and_then(|(name, v)| {
            Some((
                name.trim(),
                v.trim().strip_suffix('.')?.parse::<i64>().ok()?,
            ))
        });
    let Some((name, version)) = named else {
        return Err(Error::unread(format!(
            "{model_file} does not exist, and the patch does not start with `Patch for NAME, version N.`"
        )));
    };
    let expected = moving::file_name(name);
    let given = std::path::Path::new(model_file)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    if given != expected {
        return Err(Error::unread(format!(
            "{model_file} does not exist; a patch for {name} creates {expected}, not {given}"
        )));
    }
    let text = format!("Model {name}, version {version}.\n");
    Ok((name.to_string(), text))
}

/// The patch with what it was written against, the text `base` of the model
/// called `file`: what it changes, and what it relies on.
pub fn record(ws: &Workspace, file: &str, base: &str, patch: &str) -> Result<String> {
    let patch = &*patch_json::text_of(patch);
    let used = used_with_patch(ws, file, base, patch).unwrap_or_default();
    let relied = qed_model::merging::relied(base, patch, &used);
    original::with_original(base, patch, &relied).map_err(|e| Error::unread(e.to_string()))
}

/// The models a model uses once a patch is applied: a model the patch
/// creates uses nothing yet, and `Use House.` adds to what the model uses
/// before the patch is applied. `qed apply` and `qed change` read the same.
pub fn used_with_patch(
    ws: &Workspace,
    model_file: &str,
    model_text: &str,
    patch_text: &str,
) -> Result<Vec<Model>> {
    let exists = ws.exists(model_file);
    let added = tuml::workspace::patch_uses(patch_text);
    if added.is_empty() {
        return if exists {
            ws.used(model_file, model_text)
        } else {
            Ok(Vec::new())
        };
    }
    let mut names = if exists {
        tuml::workspace::uses_of(model_text)
    } else {
        Vec::new()
    };
    names.extend(added);
    let header = format!("Model Patched, version 1, uses {}.\n", names.join(" and "));
    ws.used(model_file, &header)
}
