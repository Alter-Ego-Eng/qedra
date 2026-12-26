//! The words of TypeScript a printing grammar cannot spell from a text: a
//! string literal, a documentation comment, as `prettier` writes them, and a
//! name in camel case. The word classes `CAMEL_NAME`, `TYPESCRIPT_STRING`, `TYPESCRIPT_DOC` and
//! `TYPESCRIPT_MEMBER_DOC` of the printing grammars.

use std::fmt::Write as _;

/// The widest line of prettier's default layout.
pub const WIDTH: usize = 80;

/// A string literal: JSON's escapes are JavaScript's, and prettier chooses
/// between the quotes as ruff does.
pub fn literal(text: &str) -> String {
    super::python::literal(text)
}

/// `check_all` to `checkAll`.
pub fn camel(name: &str) -> String {
    let mut words = name.split('_');
    let first = words.next().unwrap_or_default().to_string();
    words.fold(first, |all, word| {
        let mut letters = word.chars();
        let capital = letters.next().map(|c| c.to_ascii_uppercase());
        all + &capital.into_iter().chain(letters).collect::<String>()
    })
}

/// A word of a comment, which cannot close it, nor be read as a tag
/// (`@deprecated` marks a name, `@ts-ignore` hides an error).
fn word(text: &str) -> String {
    let text = text.replace("*/", "*\\/");
    match text.starts_with('@') {
        true => format!("\\{text}"),
        false => text,
    }
}

/// A documentation comment wrapped to lines of [`WIDTH`] columns that start
/// after `indent` spaces, which are not written. Paragraphs are separated by
/// blank lines. Without a line break at its end.
pub fn doc(text: &str, indent: usize) -> String {
    let paragraphs: Vec<Vec<String>> = text
        .split("\n\n")
        .map(|p| p.split_whitespace().map(word).collect())
        .collect();
    if let [one] = paragraphs.as_slice() {
        let line = format!("/** {} */", one.join(" "));
        if indent + line.chars().count() <= WIDTH {
            return line;
        }
    }
    let mut out = String::from("/**\n");
    for (n, words) in paragraphs.iter().enumerate() {
        if n > 0 {
            out.push_str(" *\n");
        }
        let mut line = String::from(" *");
        for word in words {
            let full = indent + line.chars().count() + 1 + word.chars().count() > WIDTH;
            if full && line != " *" {
                let _ = writeln!(out, "{line}");
                line = String::from(" *");
            }
            line.push(' ');
            line.push_str(word);
        }
        let _ = writeln!(out, "{line}");
    }
    out + " */"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_written_as_javascript_does() {
        assert_eq!(camel("check_all"), "checkAll");
        assert_eq!(camel("parse"), "parse");
    }

    #[test]
    fn a_comment_is_closed_by_nothing_in_it() {
        assert_eq!(doc("One line.", 0), "/** One line. */");
        assert_eq!(doc("a */ b", 0), "/** a *\\/ b */");
        assert_eq!(doc("@ts-ignore", 0), "/** \\@ts-ignore */");
        assert_eq!(doc("ada@example.org", 0), "/** ada@example.org */");
        assert_eq!(doc("One.\n\nTwo.", 2), "/**\n * One.\n *\n * Two.\n */");
        let long = doc(&"word ".repeat(40), 2);
        assert!(long.lines().all(|l| l.len() <= 78), "{long}");
    }
}
