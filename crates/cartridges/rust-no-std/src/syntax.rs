//! Rust's syntax as its metamodel (`model/self/rust.tuml`) has it: the
//! builders the cartridge uses, and the printing grammar
//! `model/grammar/rust.print.ebnf` that writes the file and its items
//! (step 54d). Bodies and the items rustfmt lays out by width are still
//! text (slice 4).

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
pub(super) use qed_model::rust::{Field, Item, SourceFile, Variant};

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

/// A function: its documentation, attributes, signature and body (lines
/// relative to the body's indentation).
pub(super) fn function(
    documentation: Option<String>,
    attributes: &[&str],
    signature: impl Into<String>,
    body: impl Into<String>,
) -> Item {
    Item::Function {
        documentation,
        attributes: attributes.iter().map(|a| (*a).to_string()).collect(),
        signature: signature.into(),
        body: body.into(),
    }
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
                        target: "Counter".into(),
                        items: vec![function(
                            Some("The count.".into()),
                            &["#[must_use]"],
                            "pub fn count(&self) -> u8",
                            "if a {\n    b\n} else {\n    c\n}",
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
