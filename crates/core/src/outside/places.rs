//! Where a problem of an outside cartridge is written: in its own files,
//! never in qed's or in the model's.

use qed_model::ir::{Diagnostic, Severity};
use qed_model::tuml::names::words;
use serde_json::{Value, json};

use crate::contract::normalised;
use crate::{Error, Result};

/// The problems found so far, each at its place.
pub(crate) struct Problems {
    /// The rule of what qed itself finds: `Gen.NAME`.
    rule: String,
    found: Vec<Value>,
}

impl Problems {
    /// For the cartridge `name`.
    pub(crate) fn new(name: &str) -> Problems {
        Problems::of(format!("Gen.{name}"))
    }

    pub(crate) fn of(rule: String) -> Problems {
        Problems {
            rule,
            found: Vec::new(),
        }
    }

    pub(crate) fn at(&mut self, file: &str, line: u32, column: u32, rule: &str, message: String) {
        self.found.push(json!({
            "rule": rule,
            "message": message,
            "location": {"file": file, "line": line, "column": column},
        }));
    }

    pub(crate) fn own(&mut self, file: &str, line: u32, column: u32, message: String) {
        let rule = self.rule.clone();
        self.at(file, line, column, &rule, message);
    }

    pub(crate) fn warn(&mut self, file: &str, line: u32, column: u32, message: String) {
        self.own(file, line, column, message);
        if let Some(p) = self.found.last_mut() {
            p["severity"] = json!("warning");
        }
    }

    /// What a gate says of a text.
    pub(crate) fn gate(&mut self, file: &str, (line, column): (u32, u32), d: &Diagnostic) {
        self.at(
            file,
            line,
            column,
            &d.rule,
            format!("{}: {}", d.element, d.message),
        );
        if let Some(p) = self.found.last_mut() {
            p["element"] = json!(d.element);
            p["hint"] = json!(d.hint);
            if d.severity == Severity::Warning {
                p["severity"] = json!("warning");
            }
        }
    }

    /// The warnings, unless there is an error: then every problem.
    pub(crate) fn done(&mut self) -> Result<Vec<Value>> {
        let found = normalised(Value::Array(self.found.clone()));
        if found.iter().any(|p| p["severity"] == "error") {
            return Err(self.error());
        }
        Ok(found)
    }

    /// Every error, as one.
    pub(crate) fn error(&self) -> Error {
        let problems = normalised(Value::Array(self.found.clone()));
        let lines: Vec<String> = problems
            .iter()
            .filter(|p| p["severity"] == "error")
            .map(told)
            .collect();
        Error::Refused {
            message: lines.join("\n"),
            problems,
        }
    }
}

/// `kit.tuml:3:5: a Kit has no attribute …`.
pub fn told(p: &Value) -> String {
    let message = p["message"].as_str().unwrap_or_default();
    match p["location"].as_object() {
        Some(at) => format!(
            "{}:{}:{}: {message}",
            at["file"].as_str().unwrap_or_default(),
            at["line"],
            at["column"]
        ),
        None => message.to_string(),
    }
}

/// The line of the rule `name` of a grammar.
pub(crate) fn of_rule(text: &str, name: &str) -> u32 {
    let at = text.lines().position(|l| {
        l.trim_start()
            .strip_prefix(name)
            .is_some_and(|r| r.trim_start().starts_with(['=', 'r']) && r.starts_with([' ', '=']))
    });
    number(at)
}

fn number(line: Option<usize>) -> u32 {
    line.and_then(|n| u32::try_from(n + 1).ok()).unwrap_or(1)
}

/// The place in a transformation of what its engine says: it names the
/// mapping, `Make Kit from Model, parts: …`, and most often the item.
pub(crate) fn in_transformation(text: &str, said: &str) -> (u32, u32) {
    // The innermost mapping: one inside another names both.
    let head = match said.rfind(": Make ") {
        Some(at) => Some(&said[at + ": Make ".len()..]),
        None => said.strip_prefix("Make "),
    };
    let Some(head) = head else {
        return (named(text, said), 1);
    };
    let (mapping, rest) = match (head.find(','), head.find(':')) {
        (Some(c), Some(d)) if c < d => (&head[..c], &head[c + 1..d]),
        (_, Some(d)) => (&head[..d], ""),
        _ => (head, ""),
    };
    let (made, from) = mapping.split_once(" from ").unwrap_or((mapping, ""));
    let word = |line: &str, w: &str| line.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| {
        l.starts_with("Make ")
            && word(l.split(" from ").next().unwrap_or(l), made)
            && (from.is_empty() || word(l, from))
    });
    let Some(at) = at else { return (1, 1) };
    // The item of the attribute: `- parts: …`, before the next mapping.
    let item = format!("- {}:", rest.trim());
    let inner = lines[at + 1..]
        .iter()
        .take_while(|l| l.is_empty() || l.starts_with([' ', '>']))
        .position(|l| l.trim_start().starts_with(&item));
    match (rest.is_empty(), inner) {
        (false, Some(n)) => (number(Some(at + 1 + n)), 5),
        _ => (number(Some(at)), 1),
    }
}

/// The first line that holds a name `said` puts in quotes, or a class it
/// names, for what names no mapping.
fn named(text: &str, said: &str) -> u32 {
    let quoted = said.split('"').nth(1).map(str::to_string);
    let class = said
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|w| words(w).replace(' ', ""))
        .find(|w| text.to_lowercase().contains(w));
    let find = |w: &str| {
        text.lines()
            .position(|l| l.to_lowercase().contains(&w.to_lowercase()))
    };
    number(
        quoted
            .and_then(|q| find(&q))
            .or_else(|| class.and_then(|c| find(&c))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_found_where_it_is_written() {
        let text = "Transformation T, version 1, from A to B.\n\nMake a Kit from a Model:\n  - name: the name of the model\n  - parts: a Part from each class of the classes of the model\n\nMake a Part from a Class:\n  - name: the size of the class\n";
        let at = |said| in_transformation(text, said).0;
        assert_eq!(at("Make Part from Class, name: a Class has no \"size\""), 8);
        assert_eq!(at("Make Kit from Model: \"parts\" is not set"), 3);
        assert_eq!(
            at("Make Kit from Model, parts: Make Part from Class, name: x"),
            8
        );
        let g = "(* a grammar *)\nfile returns Kit = \"kit\" parts ;\nparts = \"x\" ;\n";
        assert_eq!((of_rule(g, "file"), of_rule(g, "parts")), (2, 3));
    }
}
