//! The Python the cartridges still lay out themselves, as `ruff format` does
//! at 88 columns: imports, a list and a docstring, for the modules that are
//! not made by a transformation. Everything else is printed by the grammar
//! `model/grammar/python.print.ebnf` (step 56c).

use std::fmt::Write as _;

/// The widest line of ruff's default layout.
pub const WIDTH: usize = 88;

/// A Python string literal, as `ruff format` quotes it.
pub use qed_model::grammar::python::literal as lit;

fn fits(line: &str) -> bool {
    line.chars().count() <= WIDTH
}

/// `head[a, b]`: on one line when it fits, else one item a line (a lone
/// item without a comma).
pub fn list(head: &str, items: &[String]) -> String {
    let one = format!("{head}[{}]", items.join(", "));
    if fits(&one) {
        return one + "\n";
    }
    let mut s = format!("{head}[\n");
    let comma = if items.len() == 1 { "" } else { "," };
    for i in items {
        let _ = writeln!(s, "    {i}{comma}");
    }
    s.push_str("]\n");
    s
}

/// `from MODULE import A, B`: on one line when it fits, else one name per
/// line in parentheses.
pub fn import_from(module: &str, names: &[String]) -> String {
    let one = format!("from {module} import {}", names.join(", "));
    if fits(&one) {
        return one + "\n";
    }
    let mut s = format!("from {module} import (\n");
    for n in names {
        let _ = writeln!(s, "    {n},");
    }
    s.push_str(")\n");
    s
}

/// A docstring at `indent`, wrapped to the line width
/// ([`qed_model::grammar::python::docstring`]).
pub fn doc(text: &str, indent: &str) -> String {
    let lines = qed_model::grammar::python::docstring(text, indent.len(), WIDTH);
    lines
        .lines()
        .map(|l| match l {
            "" => "\n".to_string(),
            l => format!("{indent}{l}\n"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_escapes_as_few_quotes_as_it_can() {
        assert_eq!(lit("plain"), r#""plain""#);
        assert_eq!(lit("it's"), r#""it's""#);
        assert_eq!(lit(r#"a "b""#), r#"'a "b"'"#);
        assert_eq!(lit(r#""it's""#), r#"'"it\'s"'"#);
        assert_eq!(lit(r#"\" \ "#), r#"'\\" \\ '"#);
        assert_eq!(lit("a\n\"b\""), "'a\\n\"b\"'");
    }

    #[test]
    fn a_docstring_is_closed_by_its_own_quotes_only() {
        assert_eq!(doc("Plain.", ""), "\"\"\"Plain.\"\"\"\n");
        for text in [
            "\"",
            "ends with a \"quote\"",
            "a \"\"\" b",
            "ends \\",
            &format!("\"{}\"", "long ".repeat(30)),
            &format!("{}\"\"\"", "x".repeat(85)),
        ] {
            let out = doc(text, "    ");
            let inner = out.trim();
            let inner = inner
                .strip_prefix("\"\"\"")
                .and_then(|t| t.strip_suffix("\"\"\""));
            let inner = inner.unwrap_or_else(|| panic!("{out}"));
            // What is left opens or closes nothing, and escapes no quote.
            let plain = inner.replace("\\\\", "").replace("\\\"", "");
            assert!(!plain.contains("\"\"\""), "{out}");
            assert!(!plain.ends_with(['"', '\\']), "{out}");
        }
    }
}
