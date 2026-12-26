//! Text formats and the lower bounds of texts and lists, checked by the
//! service: `text of at least 3 characters`, `text written as a RunId`,
//! `list of at least 1 and at most 20`. A format is one function per format
//! the model uses, matching the whole text with `regex` (linear time: no
//! back references or look-around).

use std::collections::BTreeSet;

use qed_cartridge_api::{pattern, rust};
use qed_model::ir::{Model, Parameter};

use crate::layout::WIDTH;

/// The function that tells whether a text is written as the format `id`.
pub fn checker(id: &str) -> String {
    format!("is_{}", rust::snake(id))
}

/// The formats the attributes and the parameters of the service use.
pub fn used(model: &Model) -> BTreeSet<String> {
    let attrs = model.classes.iter().flat_map(|c| c.attrs.iter());
    let events = model
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .flat_map(|m| m.transitions.iter())
        .flat_map(|t| t.event.params.iter());
    let queries = model.queries.iter().flat_map(|q| q.params.iter());
    attrs
        .filter_map(|a| a.format.clone())
        .chain(events.chain(queries).filter_map(|p| p.format.clone()))
        .collect()
}

/// The functions of the formats the service uses, each matching a whole text.
pub fn functions(model: &Model) -> String {
    let mut s = String::new();
    for id in used(model) {
        let Some(f) = pattern::find(model, &id) else {
            continue;
        };
        let doc = match &f.kind.description {
            Some(d) => d
                .lines()
                .map(|l| format!("/// {l}").trim_end().to_string())
                .collect::<Vec<_>>()
                .join("\n"),
            None => format!("/// The text format `{}` of the model.", f.kind.name),
        };
        s.push_str(&format!(
            "\n{doc}\nfn {}(text: &str) -> bool {{\n    {}\n    // A pattern that is none would refuse every text, never let one pass.\n    static FORMAT: std::sync::LazyLock<Option<regex::Regex>> =\n        std::sync::LazyLock::new(|| regex::Regex::new(PATTERN).ok());\n    FORMAT.as_ref().is_some_and(|format| format.is_match(text))\n}}\n",
            checker(&f.kind.id),
            pattern_const(&rust::string(&pattern::anchored(f.pattern))),
        ));
    }
    s
}

/// The constant of a pattern, on two lines when that makes it fit.
fn pattern_const(value: &str) -> String {
    let one = format!("const PATTERN: &str = {value};");
    let two = format!("const PATTERN: &str =\n        {value};");
    if 4 + one.len() <= WIDTH || 8 + value.len() + 1 > WIDTH {
        one
    } else {
        two
    }
}

/// What a value of a text is checked for, beyond its most characters: its
/// fewest characters and its format. `value` is an expression of type
/// `&str` or `&String` for one text.
pub fn text_checks(
    value: &str,
    least: Option<i64>,
    format: Option<&str>,
    words: &str,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(k) = least {
        out.push((
            format!("{value}.chars().count() < {k}"),
            format!(
                "the {words} must have at least {k} character{}",
                if k == 1 { "" } else { "s" }
            ),
        ));
    }
    if let Some(f) = format {
        out.push((
            format!("!{}({value})", checker(f)),
            format!("the {words} must be written as {f}"),
        ));
    }
    out
}

/// Whether a parameter is checked when it arrives.
pub fn checked(p: &Parameter) -> bool {
    p.range.is_some() || p.length.is_some() || p.minimum_length.is_some() || p.format.is_some()
}
