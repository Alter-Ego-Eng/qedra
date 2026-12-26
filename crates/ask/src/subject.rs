//! The model a question is asked of: its text and those of the models it
//! uses, its names, and its sentences quoted by position.

use std::collections::BTreeMap;

use qed_model::answers::Quote;
use qed_model::ir::{Attribute, Class, Model, Sensitivity};
use qed_model::tuml::names::{last_segment, words};
use qed_model::tuml::{self, Error, Pos, SourceMap};

/// The text of a model, and the model read from it.
pub struct Source {
    pub text: String,
    pub model: Model,
    positions: SourceMap,
}

/// A model with the models it uses.
pub struct Subject {
    /// The model asked first, then the models it uses.
    pub(crate) sources: Vec<Source>,
    /// The models the first uses, as its text is read with.
    pub(crate) used: Vec<Model>,
    /// The model with the declarations of those it uses.
    pub(crate) all: Model,
}

impl Subject {
    /// The model of `text`, with the models it uses, each with its text
    /// (a used model's sentences are quoted only when its text is given).
    pub fn new(text: &str, used: Vec<(Model, Option<String>)>) -> Result<Subject, Error> {
        let models: Vec<Model> = used.iter().map(|u| u.0.clone()).collect();
        let (model, positions) = tuml::parse_located_with(text, &models)?;
        let all = tuml::workspace::compose(&model, &models);
        let mut sources = vec![Source {
            text: text.to_string(),
            model,
            positions,
        }];
        for (m, t) in used {
            let Some(t) = t else { continue };
            if let Ok(positions) = tuml::positions(&t) {
                sources.push(Source {
                    text: t,
                    model: m,
                    positions,
                });
            }
        }
        Ok(Subject {
            sources,
            used: models,
            all,
        })
    }

    pub(crate) fn class(&self, name: &str) -> Option<&Class> {
        class_in(&self.all, name)
    }

    /// The class and those it is a kind of, nearest first.
    pub(crate) fn lineage(&self, id: &str) -> Vec<&Class> {
        lineage(&self.all, id)
    }

    pub(crate) fn attribute(&self, id: &str) -> Option<&Attribute> {
        self.all
            .classes
            .iter()
            .flat_map(|c| &c.attrs)
            .find(|a| a.id == id)
    }

    /// Whether the values of the attribute are never shown.
    pub(crate) fn sensitive(&self, id: &str) -> Option<&Sensitivity> {
        self.attribute(id)?.sensitivity.as_ref()
    }

    /// Whether an element of this id is written in a text given.
    pub(crate) fn located(&self, id: &str) -> bool {
        self.sources.iter().any(|s| s.positions.contains_key(id))
    }

    /// Where the element is written: its source and its place there, for
    /// the order of answers.
    pub(crate) fn place(&self, id: &str) -> (usize, u32, u32) {
        self.sources
            .iter()
            .enumerate()
            .find_map(|(k, s)| s.positions.get(id).map(|p| (k, p.line, p.column)))
            .unwrap_or((usize::MAX, 0, 0))
    }

    /// The attribute a value written for an instance is of (`Ann.email`).
    pub(crate) fn slot_feature(&self, id: &str) -> Option<&str> {
        let (instance, feature) = id.split_once('.')?;
        let i = self.all.instances.iter().find(|i| i.name == instance)?;
        i.slots
            .iter()
            .map(|s| s.feature.as_str())
            .find(|f| last_segment(f) == feature)
    }

    /// The sentence that writes an element, as it is written: from the line
    /// it starts on to its end, without its description. None for a value
    /// that is personal data or a secret: it is never shown.
    pub(crate) fn quote(&self, id: &str) -> Option<Quote> {
        let slot = self.slot_feature(id);
        if slot.is_some_and(|f| self.sensitive(f).is_some()) {
            return None;
        }
        let instance = self.all.instances.iter().any(|i| i.name == id);
        let (k, source, pos) = self
            .sources
            .iter()
            .enumerate()
            .find_map(|(k, s)| s.positions.get(id).map(|p| (k, s, *p)))?;
        let lines: Vec<&str> = source.text.lines().collect();
        let first = lines.get(pos.line as usize - 1)?;
        let text = if slot.is_some() || instance {
            // Only this value, or the instance's name: another on the same
            // line may be one that is not shown.
            let next = source
                .positions
                .values()
                .filter(|p| p.line == pos.line && p.column > pos.column)
                .map(|p| p.column)
                .min();
            let line: String = match next {
                Some(c) => first.chars().take(c as usize - 1).collect(),
                None => (*first).to_string(),
            };
            let line = line.trim().trim_end_matches(['-', '*', ' ']).to_string();
            match line
                .rfind("- ")
                .filter(|_| next.is_some() || slot.is_some())
            {
                Some(i) => line[i..].to_string(),
                None => line,
            }
        } else {
            // Who holds an actor and what meets a requirement are lists.
            let listed = self.all.actors.iter().any(|a| a.id == id)
                || self.all.requirements.iter().any(|r| r.id == id);
            sentence(&lines, pos, listed)
        };
        Some(Quote {
            model: (k > 0).then(|| source.model.name.clone()),
            line: i64::from(pos.line),
            text,
        })
    }
}

/// The lines of a sentence that starts at `pos`: those after its first that
/// are written further in and begin neither an item, a description nor an
/// empty line, or with `items`, its items too, without the descriptions
/// between. The margin of the first line is left out of each.
fn sentence(lines: &[&str], pos: Pos, items: bool) -> String {
    let at = pos.line as usize - 1;
    let margin = |l: &str| l.len() - l.trim_start().len();
    let own = margin(lines[at]);
    let mut out = vec![lines[at].trim_end().get(own..).unwrap_or("").to_string()];
    for l in &lines[at + 1..] {
        let bare = l.trim();
        if items && bare.starts_with('>') {
            continue;
        }
        let item = bare.starts_with(['-', '*']) && !items;
        if bare.is_empty() || margin(l) <= own || bare.starts_with('>') || item {
            break;
        }
        out.push(l.trim_end().get(own..).unwrap_or("").to_string());
    }
    out.join("\n")
}

pub(crate) fn class_in<'m>(model: &'m Model, name: &str) -> Option<&'m Class> {
    model.classes.iter().find(|c| c.name == name).or_else(|| {
        model
            .classes
            .iter()
            .find(|c| c.synonyms.iter().any(|s| s == name))
    })
}

pub(crate) fn lineage<'m>(model: &'m Model, id: &str) -> Vec<&'m Class> {
    let mut out: Vec<&Class> = Vec::new();
    let mut next = Some(id.to_string());
    while let Some(id) = next {
        let Some(c) = model.classes.iter().find(|c| c.id == id) else {
            break;
        };
        if out.iter().any(|o| o.id == c.id) {
            break;
        }
        out.push(c);
        next = c.superclass.clone();
    }
    out
}

/// An error that is not about one word of the question.
pub(crate) fn error_at_start(message: impl Into<String>) -> Error {
    error(
        Pos {
            line: 1,
            column: 1,
            patch: true,
        },
        message,
    )
}

pub(crate) fn error(pos: Pos, message: impl Into<String>) -> Error {
    Error {
        pos,
        message: message.into(),
        expected: Vec::new(),
        unknown: None,
        candidates: Vec::new(),
        more: None,
    }
}

/// The error of a name the model does not have, with those it could be.
pub(crate) fn unknown(
    pos: Pos,
    name: &str,
    message: impl Into<String>,
    candidates: impl IntoIterator<Item = String>,
) -> Error {
    let mut c: Vec<String> = candidates.into_iter().collect();
    c.sort();
    c.dedup();
    Error {
        unknown: Some(name.to_string()),
        candidates: c,
        ..error(pos, message)
    }
}

/// `a, b and c`, at most the first five and how many more.
pub(crate) fn listed(names: &[String]) -> String {
    let shown: Vec<&str> = names.iter().take(5).map(String::as_str).collect();
    let more = names.len() - shown.len();
    match (shown.split_last(), more) {
        (None, _) => "none".into(),
        (Some((last, [])), 0) => (*last).to_string(),
        (Some((last, rest)), 0) => format!("{} and {last}", rest.join(", ")),
        _ => format!("{} and {more} more", shown.join(", ")),
    }
}

/// The words of an element's own name (`Pump.alarmCount`: `alarm count`).
pub(crate) fn name_words(id: &str) -> String {
    words(last_segment(id))
}

/// Which attributes an answer read and does not show.
#[derive(Default)]
pub(crate) struct Hidden(BTreeMap<String, ()>);

impl Hidden {
    pub(crate) fn add(&mut self, attribute: &str) {
        self.0.insert(name_words(attribute), ());
    }
    pub(crate) fn names(self) -> Vec<String> {
        self.0.into_keys().collect()
    }
}
