//! What a command found in the texts it was given: problems reading them,
//! or the diagnostics of the gate and of the generators.

use qed_model::ir::{Diagnostic, Model, Severity};
use qed_model::lexicon::Lexicon;
use qed_model::tuml;
use qed_model::tuml::patch_json::Places;
use serde_json::{Value, json};

use crate::Error;
use crate::contract::{self, Run};
use crate::report::{self, Format, Location, Reading, Sources};

/// A text that does not read, with every problem found in it.
#[derive(Debug, Clone)]
pub struct Unread {
    pub problems: Vec<tuml::Error>,
    /// The model's name and text.
    pub model: (String, String),
    pub patch: Option<(String, String)>,
    /// Where the parts of the patch are in the JSON it was written as.
    pub places: Option<Places>,
}

impl Unread {
    pub fn of_model(problems: Vec<tuml::Error>, file: &str, text: &str) -> Unread {
        Unread {
            problems,
            model: (file.to_string(), text.to_string()),
            patch: None,
            places: None,
        }
    }

    pub fn reading<'a>(&'a self, lexicon: &'a Lexicon) -> Reading<'a> {
        Reading {
            problems: &self.problems,
            model: (&self.model.0, &self.model.1),
            patch: self.patch.as_ref().map(|(f, t)| (f.as_str(), t.as_str())),
            places: self.places.as_ref(),
            lexicon,
        }
    }
}

/// A model's text that does not read, as an error: `message` is what the
/// command says, of the first problem; the problems are all of them.
pub(crate) fn unread_model(
    message: String,
    file: &str,
    text: &str,
    used: &[Model],
    lexicon: &Lexicon,
) -> Error {
    match tuml::parse_all_with(text, used) {
        Err(problems) => Error::Refused {
            message,
            problems: contract::normalised(
                Unread::of_model(problems, file, text)
                    .reading(lexicon)
                    .json(),
            ),
        },
        Ok(_) => Error::unread(message),
    }
}

/// Whether the gate was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Asked {
    /// It was not: the text does not read, or the command asks no gate.
    #[default]
    Not,
    /// There is none to ask, so nothing was checked.
    NoGate,
    /// It answered.
    Answered,
}

impl Asked {
    pub fn of<T>(answer: &Option<T>) -> Asked {
        match answer {
            Some(_) => Asked::Answered,
            None => Asked::NoGate,
        }
    }
}

/// Everything a command found.
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub unread: Vec<Unread>,
    pub diagnostics: Vec<Diagnostic>,
    /// Where each diagnostic is, in their order.
    pub locations: Vec<Option<Location>>,
    pub asked: Asked,
}

impl Found {
    pub fn unread(unread: Unread) -> Found {
        Found {
            unread: vec![unread],
            ..Found::default()
        }
    }

    pub fn located(diagnostics: Vec<Diagnostic>, asked: Asked, sources: &Sources<'_>) -> Found {
        Found {
            locations: diagnostics.iter().map(|d| sources.locate(d)).collect(),
            diagnostics,
            unread: Vec::new(),
            asked,
        }
    }

    /// What the gate answered; `None` when there is no gate.
    pub fn gate(answer: Option<Vec<Diagnostic>>, sources: &Sources<'_>) -> Found {
        let asked = Asked::of(&answer);
        Found::located(answer.unwrap_or_default(), asked, sources)
    }

    /// Tells the places in the patch `file` by where they are in the JSON it
    /// was written as.
    pub fn place_in(&mut self, file: &str, places: &Places) {
        for l in self.locations.iter_mut().flatten() {
            if l.file == file {
                (l.file, l.line, l.column) = report::placed(places, file, l.line, l.column);
            }
        }
        for u in self.unread.iter_mut().filter(|u| u.patch.is_some()) {
            u.places = Some(places.clone());
        }
    }

    /// Whether no error was found; it says nothing of a gate not asked.
    pub fn no_error(&self) -> bool {
        self.unread.is_empty()
            && !self
                .diagnostics
                .iter()
                .any(|d| d.severity == Severity::Error)
    }

    /// Whether the model passes: no error, and no gate missing.
    pub fn passes(&self) -> bool {
        self.no_error() && self.asked != Asked::NoGate
    }

    /// Every problem, as the reports give them (a JSON array).
    pub fn problems(&self, lexicon: &Lexicon) -> Value {
        let mut out = Vec::new();
        for u in &self.unread {
            if let Value::Array(items) = u.reading(lexicon).json() {
                out.extend(items);
            }
        }
        if let Value::Array(items) = report::json(&self.diagnostics, &self.locations) {
            out.extend(items);
        }
        Value::Array(out)
    }

    /// The contract's object. When there was no gate to ask, it says so:
    /// `passes` is false and `checked` is false.
    pub fn result(&self, run: &Run, lexicon: &Lexicon) -> Value {
        let mut out = run.result(self.problems(lexicon));
        if self.asked == Asked::NoGate {
            out["passes"] = json!(false);
            out["checked"] = json!(false);
        }
        out
    }

    /// As the command `run` shows it.
    pub fn render(&self, format: Format, run: &Run, lexicon: &Lexicon) -> String {
        if format == Format::Json {
            return contract::text(&self.result(run, lexicon));
        }
        let mut out: String = self
            .unread
            .iter()
            .map(|u| u.reading(lexicon).render(format, run))
            .collect();
        // A text that does not read is not shown to the gate.
        if self.unread.is_empty() || !self.diagnostics.is_empty() {
            out += &match format {
                Format::Markdown => report::markdown(&self.diagnostics, &self.locations),
                _ => report::text(&self.diagnostics, &self.locations),
            };
        }
        if self.asked == Asked::NoGate && self.no_error() {
            const NOT: &str = "not checked, there is no gate";
            out = match format {
                Format::Markdown => out.replacen(PASSES, NOT, 1),
                _ => format!("{}qed: {NOT}\n", self.without_verdict(out)),
            };
        }
        out
    }

    /// The text form without the sentence that one model passes.
    pub(crate) fn without_verdict(&self, text: String) -> String {
        let verdict = format!("qed: {PASSES}\n");
        match text.strip_suffix(&verdict) {
            Some(rest) => rest.to_string(),
            None => text,
        }
    }
}

/// What the text and Markdown reports say of a model without errors.
const PASSES: &str = "the model passes the gate";
