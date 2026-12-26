//! The interface of qed as a library (step 60), from `model/self/library.tuml`:
//! the trait `qed_core` implements, its reference, and the binding of each
//! language. The
//! transformation `model/transformations/interface.tuml` makes the interface
//! independently of any language; each file is printed by a grammar of its
//! own, so a new language is a new line of [`FILES`] and its grammar.

use std::sync::LazyLock;

use qed_cartridge_api::{CartridgeError, Emitter};
use qed_model::grammar::printing;
use qed_model::grammar::unparse::print;
use qed_model::ir::Model;
use qed_model::metamodels;
use qed_model::transformation::Transformation;

static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
    qed_model::tuml::transformation::parse(include_str!(
        "../../../../model/transformations/interface.tuml"
    ))
    .unwrap_or_else(|e| panic!("model/transformations/interface.tuml: {e}"))
});

/// Each file, with the name and the text of the grammar that prints it.
const FILES: [(&str, &str, &str); 9] = [
    (
        "rust/operations.rs",
        "library.rust",
        include_str!("../../../../model/grammar/library.rust.print.ebnf"),
    ),
    (
        "python/binding.rs",
        "library.pyo3",
        include_str!("../../../../model/grammar/library.pyo3.print.ebnf"),
    ),
    (
        "python/_errors.py",
        "library.python",
        include_str!("../../../../model/grammar/library.python.print.ebnf"),
    ),
    (
        "python/_core.pyi",
        "library.stubs",
        include_str!("../../../../model/grammar/library.stubs.print.ebnf"),
    ),
    (
        "typescript/binding.rs",
        "library.napi",
        include_str!("../../../../model/grammar/library.napi.print.ebnf"),
    ),
    (
        "typescript/native.ts",
        "library.native",
        include_str!("../../../../model/grammar/library.native.print.ebnf"),
    ),
    (
        "typescript/errors.ts",
        "library.errors",
        include_str!("../../../../model/grammar/library.errors.print.ebnf"),
    ),
    (
        "typescript/library.ts",
        "library.typescript",
        include_str!("../../../../model/grammar/library.typescript.print.ebnf"),
    ),
    (
        "docs/library.md",
        "library.docs",
        include_str!("../../../../model/grammar/library.docs.print.ebnf"),
    ),
];

pub(super) fn emit(model: &Model, out: &mut Emitter) -> Result<(), CartridgeError> {
    let fail = CartridgeError::Transformation;
    let input = serde_json::to_value(model).map_err(|e| fail(e.to_string()))?;
    let value = qed_transform::run(
        &TRANSFORMATION,
        &[metamodels::qed()],
        metamodels::interface(),
        &[input],
    )
    .map_err(fail)?;
    for (path, name, text) in FILES {
        let grammar = printing::parse_ebnf(name, text).map_err(|e| fail(format!("{name}: {e}")))?;
        let printed =
            print(&grammar, "interface", &value).map_err(|e| fail(format!("{name}: {e}")))?;
        out.emit(path, printed)?;
    }
    Ok(())
}
