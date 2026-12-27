//! The words of Python a printing grammar cannot spell from a text: a string
//! literal and a docstring, as `ruff format` writes them. The word classes
//! `PYTHON_STRING`, `PYTHON_DOC`, `PYTHON_MODULE_DOC` and `PYTHON_PARTS` of the printing
//! grammars, and the Python cartridges that lay out their own text.

use std::fmt::Write as _;

/// The widest line of ruff's default layout.
pub const WIDTH: usize = 88;

/// A Python string literal: in double quotes with JSON's escapes, which are
/// Python's; in single ones when that escapes fewer quotes, as ruff does.
pub fn literal(text: &str) -> String {
    let double = serde_json::to_string(text).expect("a string is JSON");
    if text.matches('"').count() <= text.matches('\'').count() {
        return double;
    }
    // Every `\"` of the JSON is a quote of the text: the backslashes of the
    // text are doubled, so an odd run ends in the one that escapes.
    let mut out = String::from("'");
    let mut chars = double[1..double.len() - 1].chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => unreachable!("JSON ends no string in a backslash"),
            },
            '\'' => out.push_str("\\'"),
            _ => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// A regular expression as a Python literal: a raw text when it holds no
/// quote or line break and does not end in a backslash, else an escaped one.
pub fn pattern(text: &str) -> String {
    if text.contains(['"', '\n']) || text.ends_with('\\') {
        literal(text)
    } else {
        format!("r\"{text}\"")
    }
}

/// A text as string literals one a line, split at its spaces so that each
/// line, after `indent` spaces that are not written, takes at most `width`
/// columns; Python joins them. Without a line break at its end.
pub fn literals(text: &str, indent: usize, width: usize) -> String {
    let mut parts = vec![String::new()];
    for word in text.split_inclusive(' ') {
        let last = parts.last_mut().expect("a part");
        let longer = format!("{last}{word}");
        if last.is_empty() || indent + literal(&longer).chars().count() <= width {
            *last = longer;
        } else {
            parts.push(word.to_string());
        }
    }
    let lines: Vec<String> = parts.iter().map(|p| literal(p)).collect();
    lines.join("\n")
}

/// The text of a Python docstring (`"""…"""`), which it cannot close: its
/// backslashes are kept as they are written, and no three quotes stand
/// together. A quote at either end is set apart from the docstring's own by
/// a space, as `ruff format` does.
pub fn escaped(text: &str) -> String {
    let mut out = text.replace('\\', r"\\").replace("\"\"\"", r#"\"\"\""#);
    if out.starts_with('"') {
        out.insert(0, ' ');
    }
    if out.ends_with('"') {
        out.push(' ');
    }
    out
}

/// A docstring wrapped to lines of `width` columns that start after
/// `indent` spaces, which are not written: one line when it fits, or when
/// its text takes one line (ruff then closes it there). Paragraphs are
/// separated by blank lines. Without a line break at its end.
pub fn docstring(text: &str, indent: usize, width: usize) -> String {
    let text = &escaped(text);
    let one = format!("\"\"\"{text}\"\"\"");
    // A line and its break take one column more than the text.
    if indent + one.chars().count() < width && !text.contains('\n') {
        return one;
    }
    // Room for closing quotes: a docstring that does not fit on one line
    // takes two at least, as ruff and black keep it.
    let width = width - 3 - indent;
    let mut out = String::new();
    for (n, paragraph) in text.split("\n\n").enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let mut line = if n == 0 {
            "\"\"\"".to_string()
        } else {
            String::new()
        };
        let mut empty = true;
        for word in paragraph.split_whitespace() {
            if !empty && line.chars().count() + 1 + word.chars().count() > width {
                let _ = writeln!(out, "{line}");
                line.clear();
                empty = true;
            }
            if !empty || (line.ends_with('"') && word.starts_with('"')) {
                line.push(' ');
            }
            line.push_str(word);
            empty = false;
        }
        let _ = writeln!(out, "{line}");
    }
    // Text on one line: ruff closes the docstring on it, however long.
    if out.lines().count() == 1 {
        let line = out.trim_end_matches('\n');
        // A last quote stands apart from the closing ones.
        let space = if line.ends_with('"') { " " } else { "" };
        return format!("{line}{space}\"\"\"");
    }
    out + "\"\"\""
}
