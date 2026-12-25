//! Descriptions in generated artifacts.
//!
//! Model descriptions are free Markdown text, a black box for the language.
//! Cartridges must never paste them raw into a target: each target has its own
//! comment or string syntax, and a description must not be able to close it
//! (a `*/`, `-/` or `'` in prose would otherwise end the comment and inject
//! code). These helpers are the only sanctioned way to emit descriptions.

/// Description lines, with trailing spaces removed.
pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim_end)
}

/// Rust doc comments (`///`), one per line, each prefixed with `indent`.
/// Rustdoc renders Markdown, so the text is kept as is.
pub fn rust(text: &str, indent: &str) -> String {
    let mut out = String::new();
    for line in lines(text) {
        if line.is_empty() {
            out.push_str(&format!("{indent}///\n"));
        } else {
            out.push_str(&format!("{indent}/// {line}\n"));
        }
    }
    out
}

/// A Lean doc comment (`/-- ... -/`), prefixed with `indent`. Lean doc
/// comments are Markdown too; a `-/` in the text is broken up so that it
/// cannot close the comment early.
pub fn lean(text: &str, indent: &str) -> String {
    let escaped = text.replace("-/", "- /");
    let mut out = format!("{indent}/--");
    let mut first = true;
    for line in lines(&escaped) {
        if first {
            out.push(' ');
            out.push_str(line);
            first = false;
        } else if line.is_empty() {
            out.push('\n');
        } else {
            out.push_str(&format!("\n{indent}  {line}"));
        }
    }
    out.push_str(" -/\n");
    out
}

/// A single-quoted SQL string literal, for `COMMENT ON ... IS '...'`.
pub fn sql_string(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The text of a Python docstring (`"""…"""`), which it cannot close: its
/// backslashes are kept as they are written, and no three quotes stand
/// together. A quote at either end is set apart from the docstring's own by
/// a space, as `ruff format` does.
pub fn python(text: &str) -> String {
    let mut out = text.replace('\\', r"\\").replace("\"\"\"", r#"\"\"\""#);
    if out.starts_with('"') {
        out.insert(0, ' ');
    }
    if out.ends_with('"') {
        out.push(' ');
    }
    out
}

/// The first sentence (or first non-empty line, without heading markers) of a
/// description: for tooltips and other one-line displays.
pub fn summary(text: &str) -> String {
    qed_model::tuml::summary(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_comments_keep_markdown_and_blank_lines() {
        assert_eq!(
            rust("A **b**.\n\nC.", "    "),
            "    /// A **b**.\n    ///\n    /// C.\n"
        );
    }

    #[test]
    fn python_docstrings_cannot_be_closed_by_the_text() {
        assert_eq!(
            python(r#"A """; evil() """ b"#),
            r#"A \"\"\"; evil() \"\"\" b"#
        );
        assert_eq!(python(r"ends \"), r"ends \\");
        assert_eq!(python(r#""quoted""#), r#" "quoted" "#);
        assert_eq!(python(r#"a \""""#), r#"a \\\"\"\""#.to_string() + " ");
        assert_eq!(python("plain"), "plain");
    }

    #[test]
    fn lean_comments_cannot_be_closed_by_the_text() {
        assert_eq!(lean("Ends here -/ evil", ""), "/-- Ends here - / evil -/\n");
        assert_eq!(lean("One.\nTwo.", "  "), "  /-- One.\n    Two. -/\n");
    }

    #[test]
    fn sql_strings_double_quotes() {
        assert_eq!(sql_string("it's"), "'it''s'");
    }

    #[test]
    fn summary_is_the_first_sentence() {
        assert_eq!(summary("## Title here\nmore"), "Title here");
        assert_eq!(summary("One. Two."), "One.");
    }
}
