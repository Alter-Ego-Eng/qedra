//! Rust's syntax as its metamodel (`model/self/rust.tuml`) has it: the
//! builders the cartridge uses, and the printing grammar
//! `model/grammar/rust.print.ebnf` that writes the file and its items
//! (step 54d). Bodies and the items rustfmt lays out by width are still
//! text (slice 4).

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
pub(super) use qed_model::rust::{Field, Item, SourceFile, Statement, Variant};

use super::CartridgeError;

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "rust.print",
        include_str!("../../../../model/grammar/rust.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/rust.print.ebnf: {e}"))
});

/// `#[derive(Debug, Clone, Copy, PartialEq, Eq)]`: every enumeration and
/// structure qed writes is a plain value.
pub(super) const DERIVE: &str = "#[derive(Debug, Clone, Copy, PartialEq, Eq)]";

/// A source file as its text.
pub(super) fn print_file(x: &SourceFile) -> Result<String, CartridgeError> {
    let value = serde_json::to_value(x)
        .map_err(|e| CartridgeError::Transformation(format!("rust-no-std: {e}")))?;
    qed_model::grammar::unparse::print(&GRAMMAR, "source_file", &value)
        .map_err(|e| CartridgeError::Transformation(format!("rust-no-std: {e}")))
}

/// A function: its documentation, attributes, signature (head,
/// parameters, result) and body.
pub(super) fn function(
    documentation: Option<String>,
    attributes: &[&str],
    head: impl Into<String>,
    parameters: Vec<String>,
    result: Option<String>,
    body: Vec<Statement>,
) -> Item {
    Item::Function {
        documentation,
        attributes: attributes.iter().map(|a| (*a).to_string()).collect(),
        head: head.into(),
        parameters,
        result,
        body,
    }
}

/// A statement already laid out, lines after the first relative to it.
pub(super) fn line(text: impl Into<String>) -> Statement {
    Statement::Line { text: text.into() }
}

pub(super) fn comment(text: impl Into<String>) -> Statement {
    Statement::Comment { text: text.into() }
}

/// `target operator value;`, the value on the next line when the line
/// would not fit.
pub(super) fn assign(
    target: impl Into<String>,
    operator: impl Into<String>,
    value: impl Into<String>,
) -> Statement {
    Statement::Assignment {
        target: target.into(),
        operator: operator.into(),
        value: value.into(),
    }
}

/// `opening value closing` (`next.x.push(value)?;`).
pub(super) fn wrapped(
    opening: impl Into<String>,
    value: impl Into<String>,
    closing: impl Into<String>,
) -> Statement {
    Statement::Wrapped {
        opening: opening.into(),
        value: value.into(),
        closing: closing.into(),
    }
}

/// `if … else if … else …`: the branches in order (each with the `&&`
/// operands of its condition), then the last alternative.
pub(super) fn chain(
    branches: Vec<(Vec<String>, Vec<Statement>)>,
    last: Option<Vec<Statement>>,
) -> Vec<Statement> {
    let mut branches = branches.into_iter();
    let Some((conditions, body)) = branches.next() else {
        return last.unwrap_or_default();
    };
    let mut alternatives: Vec<Statement> = branches
        .map(|(conditions, body)| Statement::ElseIf { conditions, body })
        .collect();
    alternatives.extend(last.map(|body| Statement::Else { body }));
    vec![Statement::IfStatement {
        conditions,
        body,
        alternatives,
    }]
}

/// `root.link.link…`, between `opening` and `closing` when given: on one
/// line within rustfmt's chain width, else one link per line.
pub(super) fn method_chain(
    opening: Option<&str>,
    root: impl Into<String>,
    links: Vec<String>,
    closing: Option<&str>,
) -> Statement {
    Statement::Chain {
        opening: opening.map(str::to_string),
        root: root.into(),
        links,
        closing: closing.map(str::to_string),
    }
}

/// Statements already laid out at `margin` spaces, one per line.
pub(super) fn lines(text: &str, margin: usize) -> Vec<Statement> {
    let pad = " ".repeat(margin);
    text.lines()
        .map(|l| line(l.strip_prefix(pad.as_str()).unwrap_or(l)))
        .collect()
}

/// A plain enumeration: its documentation, then its values with theirs.
pub(super) fn enumeration(
    documentation: String,
    name: impl Into<String>,
    variants: Vec<(Option<String>, String)>,
) -> Item {
    Item::EnumItem {
        documentation: Some(documentation),
        attributes: vec![DERIVE.into()],
        name: name.into(),
        variants: variants
            .into_iter()
            .map(|(documentation, name)| Variant {
                documentation,
                name,
            })
            .collect(),
    }
}

/// Items already laid out as text at `margin` spaces: an empty item for
/// each empty line before them, then the text relative to the margin.
pub(super) fn verbatim(text: &str, margin: usize) -> Vec<Item> {
    let mut items = Vec::new();
    let mut rest = text;
    while let Some(r) = rest.strip_prefix('\n') {
        items.push(Item::Blank);
        rest = r;
    }
    if rest.is_empty() {
        return items;
    }
    let rest = rest.strip_suffix('\n').unwrap_or(rest);
    let pad = " ".repeat(margin);
    let lines: Vec<&str> = rest
        .split('\n')
        .map(|l| l.strip_prefix(pad.as_str()).unwrap_or(l))
        .collect();
    items.push(Item::Verbatim {
        text: lines.join("\n"),
    });
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_print_by_the_grammar() {
        let file = SourceFile {
            banner: "Generated.".into(),
            documentation: Some("A counter.\n\nNo heap.".into()),
            attributes: vec!["#![no_std]".into()],
            items: [
                verbatim("\n/// Old text.\nfn old() {\n\n    x();\n}\n", 0),
                vec![
                    Item::Blank,
                    Item::ImplBlock {
                        generics: None,
                        trait_name: None,
                        target: "Counter".into(),
                        bounds: Vec::new(),
                        items: vec![function(
                            Some("The count.".into()),
                            &["#[must_use]"],
                            "pub fn count",
                            vec!["&self".into()],
                            Some("u8".into()),
                            chain(
                                vec![(vec!["a".into()], vec![line("b")])],
                                Some(vec![line("c")]),
                            ),
                        )],
                    },
                ],
            ]
            .concat(),
        };
        assert_eq!(
            print_file(&file).unwrap(),
            "// Generated.\n//! A counter.\n//!\n//! No heap.\n#![no_std]\n\n/// Old text.\nfn old() {\n\n    x();\n}\n\nimpl Counter {\n    /// The count.\n    #[must_use]\n    pub fn count(&self) -> u8 {\n        if a {\n            b\n        } else {\n            c\n        }\n    }\n}\n"
        );
    }
}
