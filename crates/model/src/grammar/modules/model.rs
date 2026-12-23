//! The head of a model: its name and version, then its declarations.

use super::*;

pub(super) fn module() -> Module {
    Module {
        name: "model",
        uses: &["uses", "description", "declaration"],
        rules: vec![("model", model_rule())],
    }
}

fn model_rule() -> G {
    seq(vec![
        lit("Model"),
        r("UPPER"),
        lit(","),
        lit("version"),
        r("NUMBER"),
        opt(seq(vec![lit(","), r("uses")])),
        lit("."),
        d(),
        star(r("declaration")),
    ])
}
