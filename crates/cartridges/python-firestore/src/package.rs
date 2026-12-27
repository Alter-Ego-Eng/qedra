//! The Python package of a store: made by the transformation
//! `model/transformations/python-firestore.tuml`, printed by the grammar
//! `model/grammar/python.print.ebnf`, its fixed parts kept in `templates/`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use qed_cartridge_api::CartridgeError;
use qed_model::documentstore::DocumentStore;
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::unparse;
use qed_model::grammars::PrintingGrammar;
use qed_model::transformation::Transformation;
use qed_model::{metamodels, tuml};
use serde_json::Value;

/// What is the same for every model: files of parts, each after a line
/// `#: name`, by the name a `FixedPart` has.
const TEMPLATES: &[&str] = &[
    include_str!("../templates/contract.py"),
    include_str!("../templates/access.py"),
    include_str!("../templates/store.py"),
    include_str!("../templates/rights.py"),
];

static FIXED: LazyLock<BTreeMap<&str, &str>> = LazyLock::new(|| {
    let parts = TEMPLATES.iter().flat_map(|t| t.split("\n#: ").skip(1));
    parts.filter_map(|p| p.split_once('\n')).collect()
});

fn grammar(name: &str, text: &str) -> PrintingGrammar {
    parse_ebnf(name, text).unwrap_or_else(|e| panic!("model/grammar/{name}.ebnf: {e}"))
}

fn transformation(name: &str, text: &str) -> Transformation {
    tuml::transformation::parse(text)
        .unwrap_or_else(|e| panic!("model/transformations/{name}.tuml: {e}"))
}

static PYTHON_GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    grammar(
        "python.print",
        include_str!("../../../../model/grammar/python.print.ebnf"),
    )
});

static FIRESTORE_GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    grammar(
        "firestore.print",
        include_str!("../../../../model/grammar/firestore.print.ebnf"),
    )
});

static PYTHON: LazyLock<Transformation> = LazyLock::new(|| {
    transformation(
        "python-firestore",
        include_str!("../../../../model/transformations/python-firestore.tuml"),
    )
});

static FIRESTORE: LazyLock<Transformation> = LazyLock::new(|| {
    transformation(
        "firestore",
        include_str!("../../../../model/transformations/firestore.tuml"),
    )
});

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("python-firestore: {e}"))
}

/// The files of the store, by path, the Python in lines of at most `width`:
/// the modules of the package, and what Firestore reads beside it.
pub(crate) fn files(
    store: &DocumentStore,
    width: usize,
) -> Result<Vec<(String, String)>, CartridgeError> {
    let store = [serde_json::to_value(store).map_err(fail)?];
    let source = [metamodels::document_store()];
    let mut package = qed_transform::run(&PYTHON, &source, metamodels::python(), &store)
        .map_err(CartridgeError::Transformation)?;
    fixed(&mut package);
    let python = PrintingGrammar {
        width: Some(width as i64),
        ..PYTHON_GRAMMAR.clone()
    };
    let mut out = Vec::new();
    for file in package["files"].as_array().into_iter().flatten() {
        let text = unparse::print(&python, "module", &file["content"]).map_err(fail)?;
        out.push((file["path"].as_str().unwrap_or_default().to_string(), text));
    }
    let beside = qed_transform::run(&FIRESTORE, &source, metamodels::firestore(), &store)
        .map_err(CartridgeError::Transformation)?;
    for (path, rule) in [
        ("firestore.rules", "rules"),
        ("firestore.indexes.json", "indexes"),
    ] {
        let text = unparse::print(&FIRESTORE_GRAMMAR, rule, &beside[rule]).map_err(fail)?;
        out.push((path.to_string(), text));
    }
    Ok(out)
}

/// Fills the fixed parts of `value` from the templates.
fn fixed(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(fixed),
        Value::Object(fields) => {
            if let Some(Value::Object(part)) = fields.get_mut("FixedPart") {
                let name = part.get("name").and_then(Value::as_str).unwrap_or_default();
                let text = FIXED.get(name).copied().unwrap_or_default();
                part.insert("text".into(), text.trim_end().into());
            } else {
                fields.values_mut().for_each(fixed);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every fixed part the transformation names has its template, and
    /// every template is named.
    #[test]
    fn every_fixed_part_has_a_template() {
        let text = include_str!("../../../../model/transformations/python-firestore.tuml");
        let starts = text.split("a FixedPart with name ").skip(1);
        // A name, or one of two chosen by a condition.
        let named: std::collections::BTreeSet<&str> = starts
            .flat_map(|t| {
                let end = t.find(" and text").unwrap_or(t.len());
                t[..end].split('"').skip(1).step_by(2)
            })
            .collect();
        assert_eq!(named, FIXED.keys().copied().collect());
    }
}
