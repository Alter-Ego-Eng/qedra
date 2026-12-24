//! A model printed from models (step 56a): the transformation
//! `model/transformations/tuml.tuml` and the printing grammar
//! `model/grammar/tuml.print.ebnf`, both compiled to Rust by the self
//! cartridge (`generated/self/rust/sentences_of.rs`, `printer.rs`).

use serde_json::Value;

use super::print::{Detail, PrintError, summary};
use crate::ir::Model;

/// `model` as the language writes it, with descriptions to `detail`.
pub fn print_with(model: &Model, detail: Detail) -> Result<String, PrintError> {
    let document = match detail {
        Detail::Full => crate::sentences_of::run(model),
        _ => crate::sentences_of::run(&cut(model, detail)?),
    }
    .map_err(refused)?;
    crate::printer::print(&document).ok_or_else(|| PrintError {
        element: model.name.clone(),
        message: "the printing grammar has no sentence for a part of this model".into(),
    })
}

/// The refusals of the transformation (`element: message` lines) as one error.
fn refused(text: String) -> PrintError {
    let (first, rest) = text.split_once('\n').unwrap_or((&text, ""));
    let (element, message) = first.split_once(": ").unwrap_or(("", first));
    let mut message = message.to_string();
    if !rest.is_empty() {
        message = format!("{message}\n{rest}");
    }
    PrintError {
        element: element.to_string(),
        message,
    }
}

/// `model` cut down to a level of detail: descriptions summarised or
/// removed, and the cases of operations left out.
pub fn cut(model: &Model, detail: Detail) -> Result<Model, PrintError> {
    let fail = |e: serde_json::Error| PrintError {
        element: model.name.clone(),
        message: e.to_string(),
    };
    let mut input = serde_json::to_value(model).map_err(fail)?;
    descriptions(&mut input, detail);
    if let Some(Value::Array(operations)) = input.get_mut("operations") {
        for o in operations {
            o["cases"] = Value::Array(Vec::new());
        }
    }
    serde_json::from_value(input).map_err(fail)
}

/// Every description in `v` summarised, or removed for the structure.
fn descriptions(v: &mut Value, detail: Detail) {
    match v {
        Value::Object(fields) => {
            for (k, x) in fields.iter_mut() {
                match x {
                    Value::String(text) if k == "description" => {
                        *x = match detail {
                            Detail::Summary => Value::String(summary(text)),
                            _ => Value::Null,
                        };
                    }
                    _ => descriptions(x, detail),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|x| descriptions(x, detail)),
        _ => {}
    }
}
