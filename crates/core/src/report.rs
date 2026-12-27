//! Gate diagnostics for people and LLMs: plain text (compiler style, with
//! `file:line:column`), JSON, or Markdown with the offending source line.

use qed_model::clock;
use qed_model::ir::{Diagnostic, Severity};
use qed_model::lexicon::Lexicon;
use qed_model::tuml::fix::{self, Applicability, Fix};
use qed_model::tuml::patch_json::Places;
use qed_model::tuml::{self, SourceMap};
use serde_json::{Value, json};

use crate::contract::Run;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Text,
    Json,
    Markdown,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        match s {
            "text" => Some(Format::Text),
            "json" => Some(Format::Json),
            "markdown" => Some(Format::Markdown),
            _ => None,
        }
    }
}

/// Where a diagnostic's element is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    pub line: u32,
    pub column: u32,
    /// The source line (for a rule, with its condition), as written.
    pub source: String,
}

/// The texts diagnostics can point into: the model, and the patch if any.
#[derive(Default)]
pub struct Sources<'a> {
    pub model: Option<(&'a str, &'a str)>,
    pub patch: Option<(&'a str, &'a str)>,
    pub map: Option<&'a SourceMap>,
}

impl Sources<'_> {
    pub fn locate(&self, d: &Diagnostic) -> Option<Location> {
        let pos = self.map?.get(&d.element)?;
        let (file, text) = if pos.patch { self.patch? } else { self.model? };
        // The element's line; a rule head brings its condition, up to the
        // line that ends with ".".
        let mut lines = text.lines().skip(pos.line.checked_sub(1)? as usize);
        let mut source = lines.next()?.to_string();
        if source.trim_start().starts_with("Rule ") && source.trim_end().ends_with(':') {
            for l in lines {
                source.push('\n');
                source.push_str(l);
                if l.trim_end().ends_with('.') {
                    break;
                }
            }
        }
        Some(Location {
            file: file.to_string(),
            line: pos.line,
            column: pos.column,
            source,
        })
    }
}

/// What a place in the patch `file` is called when the patch was written as
/// JSON: the file with the JSON pointer to the string it is in, and the line
/// and the column in that string.
pub fn placed(places: &Places, file: &str, line: u32, column: u32) -> (String, u32, u32) {
    let (pointer, line, column) = places.at(line, column);
    (format!("{file}#{pointer}"), line, column)
}

fn level(d: &Diagnostic) -> &'static str {
    match d.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}

fn errors(diagnostics: &[Diagnostic]) -> usize {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count()
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

/// One block per diagnostic, then a summary line.
pub fn text(diagnostics: &[Diagnostic], locations: &[Option<Location>]) -> String {
    let mut out = String::new();
    for (d, loc) in diagnostics.iter().zip(locations) {
        if let Some(l) = loc {
            out += &format!("{}:{}:{}: ", l.file, l.line, l.column);
        }
        out += &format!("{}[{}] {}: {}\n", level(d), d.rule, d.element, d.message);
        if let Some(h) = &d.hint {
            out += &format!("  hint: {h}\n");
        }
    }
    out += &match errors(diagnostics) {
        0 => "qed: the model passes the gate\n".to_string(),
        n => format!("{}\n", plural(n, "error")),
    };
    out
}

/// The diagnostics with a `location` (or null) each.
pub fn json(diagnostics: &[Diagnostic], locations: &[Option<Location>]) -> Value {
    Value::Array(
        diagnostics
            .iter()
            .zip(locations)
            .map(|(d, loc)| {
                let mut v = serde_json::to_value(d).expect("diagnostics serialize");
                v["location"] = loc.as_ref().map_or(
                    Value::Null,
                    |l| json!({"file": l.file, "line": l.line, "column": l.column}),
                );
                v
            })
            .collect(),
    )
}

/// A Markdown report: a section per diagnostic, with the source line.
pub fn markdown(diagnostics: &[Diagnostic], locations: &[Option<Location>]) -> String {
    let n = errors(diagnostics);
    let mut out = if n == 0 {
        "# qed check: the model passes the gate\n".to_string()
    } else {
        format!("# qed check: {}\n", plural(n, "error"))
    };
    for (i, (d, loc)) in diagnostics.iter().zip(locations).enumerate() {
        let level = if d.severity == Severity::Error {
            "Error"
        } else {
            "Warning"
        };
        out += &format!("\n## {}. {level} {}: `{}`\n\n", i + 1, d.rule, d.element);
        if let Some(l) = loc {
            let fence = if l.source.contains("```") {
                "~~~"
            } else {
                "```"
            };
            out += &format!(
                "`{}`, line {}:\n\n{fence}tuml\n{}\n{fence}\n\n",
                l.file, l.line, l.source
            );
        }
        out += &format!("{}.\n", d.message.trim_end_matches('.'));
        if let Some(h) = &d.hint {
            out += &format!("\n**Fix:** {h}.\n", h = h.trim_end_matches('.'));
        }
    }
    out
}

/// Problems found while reading a model or a patch (syntax, names, patch
/// operations), each with its fixes: `files` are the model's and the
/// patch's file names and texts.
pub struct Reading<'a> {
    pub problems: &'a [tuml::Error],
    pub model: (&'a str, &'a str),
    pub patch: Option<(&'a str, &'a str)>,
    /// Where the parts of the patch are in the JSON it was written as.
    pub places: Option<&'a Places>,
    /// The words the hints are found with.
    pub lexicon: &'a Lexicon,
}

impl Reading<'_> {
    fn file(&self, e: &tuml::Error) -> (&str, &str) {
        match (e.pos.patch, self.patch) {
            (true, Some(p)) => p,
            _ => self.model,
        }
    }

    /// The file, the line and the column a problem is told at.
    fn place(&self, e: &tuml::Error) -> (String, u32, u32) {
        let (file, line, column) = (self.file(e).0, e.pos.line, e.pos.column);
        match self.places.filter(|_| e.pos.patch && self.patch.is_some()) {
            Some(places) => placed(places, file, line, column),
            None => (file.to_string(), line, column),
        }
    }

    /// The line quoted: of a long one (JSON is often one line), what is
    /// around the column.
    fn quoted(&self, e: &tuml::Error) -> String {
        const AROUND: usize = 100;
        let line = self.line(e);
        if line.chars().count() <= 4 * AROUND {
            return line;
        }
        let from = (e.pos.column as usize).saturating_sub(AROUND);
        let part: String = line.chars().skip(from).take(2 * AROUND).collect();
        format!("… {part} …")
    }

    fn line(&self, e: &tuml::Error) -> String {
        self.file(e)
            .1
            .lines()
            .nth(e.pos.line.saturating_sub(1) as usize)
            .unwrap_or("")
            .to_string()
    }

    fn fixes(&self, e: &tuml::Error) -> Vec<Fix> {
        // A text may hold very many problems: each is a point to stop at.
        clock::look();
        let mut out = match (e.pos.patch, self.patch) {
            (true, Some((_, patch))) => fix::fixes_with(patch, self.model.1, e),
            _ => fix::fixes_in(self.model.1, e),
        };
        // A refused phrase in the model rewritten in the language, when the
        // rewrite reads (step 37c); offered, never applied unasked.
        if !e.pos.patch
            && let Some(f) =
                tuml::fitting::rewrite(self.model.1, e.pos.line, e.pos.column, Some(self.lexicon))
        {
            out.insert(0, f);
        }
        out
    }

    /// A hint of step 37, never changing whether the text is accepted:
    /// for a verb that matches no reading, the declared verb it may mean
    /// (from the word table, when it is installed); otherwise, for a
    /// refused phrase, the clause the language reads that it may mean
    /// (from the model's readings, and the word table if any).
    fn hint(&self, e: &tuml::Error) -> Option<String> {
        if !e.verbs().is_empty() {
            return self.lexicon.verb_hint(e.verbs());
        }
        tuml::fitting::hint(
            self.model.1,
            &self.line(e),
            e.pos.column,
            Some(self.lexicon),
        )
    }

    fn fix_note(f: &Fix) -> String {
        match f.applicability {
            Applicability::MachineApplicable => format!("{} (qed fix applies it)", f.title),
            Applicability::MaybeIncorrect => f.title.clone(),
        }
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for e in self.problems {
            let (file, line, column) = self.place(e);
            out += &format!("{file}:{line}:{column}: error: {}\n", e.message);
            for f in self.fixes(e) {
                out += &format!("  fix: {}\n", Self::fix_note(&f));
            }
            if let Some(h) = self.hint(e) {
                out += &format!("  hint: {h}\n");
            }
        }
        out += &format!("{}\n", plural(self.problems.len(), "error"));
        out
    }

    pub fn json(&self) -> Value {
        Value::Array(
            self.problems
                .iter()
                .map(|e| {
                    let (file, line, column) = self.place(e);
                    let edit = |f: &Fix| match self.places.filter(|_| f.pos.patch) {
                        Some(p) => placed(p, "", f.pos.line, f.pos.column),
                        None => (String::new(), f.pos.line, f.pos.column),
                    };
                    json!({
                        "rule": "Read",
                        "severity": "error",
                        "message": e.message,
                        "hint": self.hint(e),
                        "location": {"file": file, "line": line, "column": column},
                        "fixes": self.fixes(e).iter().map(|f| json!({
                            "title": f.title,
                            "automatic": f.applicability == Applicability::MachineApplicable,
                            "edit": {"line": edit(f).1, "column": edit(f).2, "length": f.len, "text": f.text},
                        })).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        )
    }

    pub fn markdown(&self) -> String {
        let mut out = format!(
            "# qed check: {} (the text does not read as a model or patch)\n",
            plural(self.problems.len(), "error")
        );
        for (i, e) in self.problems.iter().enumerate() {
            let (file, at, column) = self.place(e);
            let line = self.quoted(e);
            let fence = if line.contains("```") { "~~~" } else { "```" };
            out += &format!(
                "\n## {}. `{file}`, line {at}, column {column}\n\n{fence}tuml\n{line}\n{fence}\n\n{}.\n",
                i + 1,
                e.message.trim_end_matches('.')
            );
            let fixes = self.fixes(e);
            if !fixes.is_empty() {
                out += "\n**Fix:** ";
                out += &fixes
                    .iter()
                    .map(Self::fix_note)
                    .collect::<Vec<_>>()
                    .join("; or ");
                out += ".\n";
            }
            if let Some(h) = self.hint(e) {
                out += &format!("\n**Hint:** {h}.\n");
            }
        }
        out
    }

    /// For an LLM: one line per problem, with its fixes; nothing repeated.
    pub fn feedback(&self) -> String {
        let line = |e: &tuml::Error| {
            let (place, line, column) = self.place(e);
            let mut l = format!(
                "{}, line {line}, column {column}: {}.",
                match place.split_once('#') {
                    Some((_, pointer)) if self.places.is_some() => pointer,
                    _ if e.pos.patch && self.patch.is_some() => "the patch",
                    _ => self.model.0,
                },
                e.message.trim_end_matches('.')
            );
            let fixes: Vec<String> = self.fixes(e).iter().map(|f| f.title.clone()).collect();
            if !fixes.is_empty() {
                l += &format!(" Fix: {}.", fixes.join("; or "));
            }
            if let Some(h) = self.hint(e) {
                l += &format!(" Hint: {h}.");
            }
            l
        };
        let head = "The patch does not follow the grammar or does not apply to the model";
        match self.problems {
            [one] => format!("{head}: {}\n", line(one)),
            many => {
                let mut out = format!("{head} ({} problems):\n", many.len());
                for e in many {
                    out += &format!("- {}\n", line(e));
                }
                out
            }
        }
    }

    /// As the command `run` shows it.
    pub fn render(&self, format: Format, run: &Run) -> String {
        match format {
            Format::Text => self.text(),
            Format::Json => run.render(self.json()),
            Format::Markdown => self.markdown(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qed_model::tuml::Pos;

    fn diag(severity: Severity, hint: Option<&str>) -> Diagnostic {
        Diagnostic {
            element: "Order.Lifecycle.Shipped".into(),
            rule: "SM.Reachable".into(),
            severity,
            message: "state Shipped cannot be reached from the initial state".into(),
            hint: hint.map(Into::into),
        }
    }

    #[test]
    fn renders_clean_model() {
        assert_eq!(text(&[], &[]), "qed: the model passes the gate\n");
    }

    #[test]
    fn renders_errors_with_hints_and_counts_only_errors() {
        let out = text(
            &[
                diag(
                    Severity::Error,
                    Some("add a transition that ends in Shipped"),
                ),
                diag(Severity::Warning, None),
            ],
            &[None, None],
        );
        assert_eq!(
            out,
            "error[SM.Reachable] Order.Lifecycle.Shipped: state Shipped cannot be reached from the initial state\n  \
             hint: add a transition that ends in Shipped\n\
             warning[SM.Reachable] Order.Lifecycle.Shipped: state Shipped cannot be reached from the initial state\n\
             1 error\n"
        );
    }

    fn located() -> (Vec<Diagnostic>, Vec<Option<Location>>) {
        let model = "Model M, version 1.\n\nState machine L for an Order:\n  - states: Draft (initial), Shipped\n";
        let map = SourceMap::from([(
            "Order.Lifecycle.Shipped".to_string(),
            Pos {
                line: 4,
                column: 30,
                patch: false,
            },
        )]);
        let sources = Sources {
            model: Some(("m.tuml", model)),
            patch: None,
            map: Some(&map),
        };
        let d = diag(
            Severity::Error,
            Some("add a transition that ends in Shipped"),
        );
        let loc = sources.locate(&d);
        (vec![d], vec![loc])
    }

    #[test]
    fn located_text_starts_with_file_line_and_column() {
        let (d, l) = located();
        assert!(text(&d, &l).starts_with("m.tuml:4:30: error[SM.Reachable]"));
    }

    #[test]
    fn json_adds_a_location() {
        let (d, l) = located();
        assert_eq!(
            json(&d, &l)[0]["location"],
            json!({"file": "m.tuml", "line": 4, "column": 30})
        );
        assert_eq!(json(&d, &[None])[0]["location"], Value::Null);
    }

    #[test]
    fn markdown_quotes_the_source_line() {
        let (d, l) = located();
        assert_eq!(
            markdown(&d, &l),
            "# qed check: 1 error\n\n## 1. Error SM.Reachable: `Order.Lifecycle.Shipped`\n\n\
             `m.tuml`, line 4:\n\n```tuml\n  - states: Draft (initial), Shipped\n```\n\n\
             state Shipped cannot be reached from the initial state.\n\n\
             **Fix:** add a transition that ends in Shipped.\n"
        );
    }
}
