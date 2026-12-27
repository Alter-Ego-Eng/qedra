//! The grammars compiled into printers.

use qed_cartridge_api::CartridgeError;

use super::compile;

/// The rules printed alone, and the function each is printed by.
const FRAGMENTS: &[(&str, &str)] = &[
    ("condition", "condition"),
    ("value", "value"),
    ("attribute_type", "attribute_type"),
    ("end_text", "end_text"),
    ("transition_label", "transition_label"),
    ("query_text", "query_text"),
    ("instance_declaration", "instance"),
    ("head", "head"),
    ("block", "block"),
    ("attribute_line", "attribute_line"),
    ("state_name", "state_name"),
    ("transition_line", "transition_line"),
    ("slot_line", "slot_line"),
];

/// qed's own language as `model/grammar/tuml.print.ebnf` prints it, over
/// the sentences of `model/self/sentences.tuml`.
pub fn tuml() -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "tuml.print",
        include_str!("../../../../../model/grammar/tuml.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(qed_model::metamodels::sentences())?;
    compile(
        &grammar,
        &[structure],
        "document",
        "model/grammar/tuml.print.ebnf",
        "sentences",
        FRAGMENTS,
    )
}

/// The transformation language as `model/grammar/transformation.print.ebnf`
/// prints it, over the IR of `model/self/transformation.tuml` itself.
pub fn transformation(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(
        "transformation.print",
        include_str!("../../../../../model/grammar/transformation.print.ebnf"),
    )
    .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    compile(
        &grammar,
        &[structure],
        "transformation",
        "model/grammar/transformation.print.ebnf",
        "transformation",
        &[],
    )
}

/// A printer compiled from the grammar `text` of `model/grammar/NAME.ebnf`,
/// from its rule `entry`, over the metamodel `module` holds in Rust.
fn over(
    metamodel: &qed_model::ir::Model,
    name: &str,
    text: &str,
    entry: &str,
    module: &str,
) -> Result<String, CartridgeError> {
    let grammar = qed_model::grammar::printing::parse_ebnf(name, text)
        .map_err(CartridgeError::Transformation)?;
    let structure = qed_cartridge_api::structure::structure(metamodel)?;
    let source = format!("model/grammar/{name}.ebnf");
    compile(&grammar, &[structure], entry, &source, module, &[])
}

/// Patches, over `model/self/patches.tuml`.
pub fn patches(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let text = include_str!("../../../../../model/grammar/patch.print.ebnf");
    over(metamodel, "patch.print", text, "patch", "patches")
}

/// Refusals (step 63b), over `model/self/patches.tuml`.
pub fn refusals(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let text = include_str!("../../../../../model/grammar/refusal.print.ebnf");
    over(metamodel, "refusal.print", text, "refusal", "patches")
}

/// Questions in their canonical form, over `model/self/questions.tuml`.
pub fn questions(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let text = include_str!("../../../../../model/grammar/question.print.ebnf");
    over(metamodel, "question.print", text, "question", "questions")
}

/// Answers, over `model/self/answers.tuml`.
pub fn answers(metamodel: &qed_model::ir::Model) -> Result<String, CartridgeError> {
    let text = include_str!("../../../../../model/grammar/answer.print.ebnf");
    over(metamodel, "answer.print", text, "answer", "answers")
}
