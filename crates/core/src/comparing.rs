//! `qed diff`: what changes from one state of a model to another, given as a
//! second text or as a patch: as data, as sentences and as a page.

use qed_model::ir::Model;
use qed_model::library::{Change, Correction, Rewording};
use qed_model::{canonical, tuml};
use qed_review::risk::{self, Hazard};
use qed_review::{Comparison, Item, compare};
use serde_json::{Value, json};

use crate::applying::{self, Notes, Options};
use crate::found::Found;
use crate::gate::Tools;
use crate::{Error, Result, Workspace};

/// The state after.
#[derive(Debug, Clone, Copy)]
pub enum After<'a> {
    /// The text of that name.
    File(&'a str),
    /// A text of the same model, beside the models it uses.
    Text(&'a str),
    /// What a patch makes of it: the patch's name, its text, and whether what
    /// has one plausible correction is corrected first.
    Patch(&'a str, &'a str, bool),
}

/// Two states of a model.
#[derive(Debug, Clone)]
pub struct States {
    pub old: Model,
    pub new: Model,
    /// The models either uses.
    pub used: Vec<Model>,
    /// What means the same in other words.
    pub reworded: Vec<Rewording>,
    pub corrections: Vec<Correction>,
}

/// What the command adds to its result.
#[derive(Debug, Clone, Default)]
pub struct Extra<'a> {
    /// Why, as whoever asked for the change says it.
    pub because: Option<&'a str>,
    /// The impact on generated code: as a page and as data.
    pub impact: Option<(String, Value)>,
}

/// A model of a text beside `file`, or every problem reading it.
fn read(ws: &Workspace, file: &str, called: &str, text: &str) -> Result<Model> {
    if !file.ends_with(".tuml") {
        return canonical::from_str(text).map_err(Error::unread);
    }
    let read = tuml::parse_all_with(text, &ws.used(file, text)?);
    Ok(read.map_err(|e| Error::unread_all(called, &e))?.0)
}

/// Read both states. `Err` of the second kind: the patch does not apply, and
/// why.
pub fn states(
    ws: &Workspace,
    file: &str,
    after: After<'_>,
    tools: &Tools<'_>,
) -> Result<std::result::Result<States, Found>> {
    let old_text = ws.text(file)?;
    let old = read(ws, file, file, &old_text)?;
    let mut corrections = Vec::new();
    let (new, new_text, beside) = match after {
        After::File(name) => {
            let text = ws.text(name)?;
            (read(ws, name, name, &text)?, text, name)
        }
        After::Text(text) => (read(ws, file, "text", text)?, text.to_string(), file),
        After::Patch(name, patch, fix) => {
            // Whether the gate accepts it is not asked.
            let quiet = Tools {
                gate: None,
                ..*tools
            };
            let options = Options {
                fix,
                ..Options::default()
            };
            let mut notes = Notes::default();
            let done = applying::apply(ws, file, (name, patch), options, &quiet, &mut notes)?;
            corrections = notes.corrections;
            match (done.model, done.texts.into_iter().next()) {
                (Some(model), Some((_, text))) => (model, text, file),
                _ => return Ok(Err(done.found)),
            }
        }
    };
    let mut used = Vec::new();
    for (name, text) in [(file, &old_text), (beside, &new_text)] {
        if name.ends_with(".tuml") {
            for m in ws.used(name, text)? {
                if !used.iter().any(|u: &Model| u.name == m.name) {
                    used.push(m);
                }
            }
        }
    }
    let corrections = corrections
        .into_iter()
        .map(|c| Correction {
            title: c.title,
            line: c.line.into(),
            column: c.column.into(),
        })
        .collect();
    Ok(Ok(States {
        reworded: tuml::rewordings(&old_text, &new_text, &used),
        old,
        new,
        used,
        corrections,
    }))
}

/// Two states compared: every form of the result comes from here.
#[derive(Debug, Clone)]
pub struct Compared<'s> {
    states: &'s States,
    comparison: Comparison<'s>,
    hazards: Vec<Hazard>,
}

impl States {
    pub fn compare(&self) -> Result<Compared<'_>> {
        let comparison = compare(&self.old, &self.new).map_err(Error::unread)?;
        Ok(Compared {
            states: self,
            hazards: risk::hazards(&comparison),
            comparison,
        })
    }

    /// The first lines of the declarations worded otherwise.
    pub fn declarations(&self) -> Vec<String> {
        let all = self.reworded.iter();
        all.map(|r| r.declaration.clone()).collect()
    }
}

impl Compared<'_> {
    /// The changes as data, the most serious first.
    pub fn changes(&self) -> Result<Vec<Change>> {
        qed_review::data(&self.comparison, &self.hazards, &self.states.used).map_err(Error::unread)
    }

    /// The review page, in Markdown.
    pub fn page(&self, extra: &Extra<'_>) -> Result<String> {
        let page = qed_review::review_of(&self.comparison, &self.hazards).map_err(Error::unread)?;
        let page = qed_review::with_rewordings(&page, &self.states.declarations());
        // The rationale and the impact go under the title. The rationale is
        // the requester's, labelled as such: qed never writes it.
        let mut under = extra.because.map(qed_review::rationale).unwrap_or_default();
        if let Some((page, _)) = &extra.impact {
            under += &format!("{page}\n");
        }
        Ok(format!("{}\n", qed_review::with_preface(&page, &under)))
    }

    /// The review for a terminal `width` columns wide.
    pub fn term(&self, extra: &Extra<'_>, color: bool, width: usize) -> Result<String> {
        let mut out = extra.because.map(qed_review::rationale).unwrap_or_default();
        let reworded = self.states.declarations();
        if !reworded.is_empty() {
            out += &format!(
                "Meaning unchanged (worded differently): {}\n",
                reworded.join("; ")
            );
        }
        out += &qed_review::term::review_of(&self.comparison, &self.hazards, color, width)
            .map_err(Error::unread)?;
        if let Some((page, _)) = &extra.impact {
            out += &format!("\n{page}");
        }
        Ok(out)
    }

    /// The object `qed diff --format json` prints.
    pub fn json(&self, extra: &Extra<'_>) -> String {
        let hazard = |h: &Hazard| {
            json!({
                "category": h.category.words(),
                "element": h.element,
                "sentence": h.sentence,
            })
        };
        let items = self.comparison.items.iter();
        crate::contract::text(&json!({
            "because": extra.because,
            "changes": items.map(Item::to_json).collect::<Vec<_>>(),
            "hazards": self.hazards.iter().map(hazard).collect::<Vec<_>>(),
            "impact": extra.impact.as_ref().map(|i| &i.1),
            "reworded": self.states.declarations(),
        }))
    }
}
