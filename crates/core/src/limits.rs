//! What a text from outside may ask for: its size, how deep a sentence
//! nests, and how much a model grows when its derived values and calls are
//! written out. Without them a few lines end the process: the parsers
//! recurse with the sentence, and a stack that overflows cannot be caught.

use qed_model::ir::Model;
use serde_json::json;

use crate::contract::normalised;
use crate::{Error, Result};

/// The parts a model may gain when it is written out: some hundred MB.
const ADDED: u64 = 2_000_000;
/// How deep a value may be once written out, in parts of its JSON.
const DEPTH: u64 = 4_000;

/// Refuse a text with a sentence that nests more than `most` deep.
pub fn nesting(file: &str, text: &str, patch: bool, most: usize) -> Result<()> {
    // A patch written as JSON is measured in words, as it is then read.
    let text = &*match patch {
        true => qed_model::tuml::patch_json::text_of(text),
        false => text.into(),
    };
    let Some(pos) = qed_model::tuml::nests_beyond(text, patch, most) else {
        return Ok(());
    };
    Err(Error::Refused {
        message: format!(
            "{file}: line {}: a sentence nests more than {most} deep",
            pos.line
        ),
        problems: normalised(json!([{
            "rule": "Read",
            "message": format!("the sentence nests more than {most} deep"),
            "hint": "write it as several rules or derived values",
            "location": {"file": file, "line": pos.line, "column": pos.column},
        }])),
    })
}

/// Refuse a model that grows beyond measure when it is written out.
pub fn growth(model: &Model) -> Result<()> {
    if qed_model::nested::growth(model, ADDED) > ADDED {
        return Err(Error::unread(format!(
            "what an event does in {} is too large when it is written as one effect, more than \
             {ADDED} parts: let fewer of the actions of one event read what the ones before set",
            model.name
        )));
    }
    match qed_model::expansion::growth(model) {
        Some(g) if g.added > ADDED || g.depth > DEPTH => Err(Error::unread(format!(
            "the derived values and calls of {} are too large when they are written out, {}: \
             use each fewer times in the next",
            model.name,
            if g.added > ADDED {
                format!("more than {ADDED} parts")
            } else {
                format!("more than {DEPTH} levels")
            }
        ))),
        _ => Ok(()),
    }
}
