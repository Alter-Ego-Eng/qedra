//! Values marked as personal data (step 58), and what a field of a dataclass
//! starts as.
//!
//! The store writes no log; what may reach one is an object that is printed,
//! an error, and a request. So a marked field is left out of the printed form
//! (`field(repr=False)`), errors never quote a value (`contract.py`), and a
//! marked value may not be a document's key, which is in its path, nor order
//! a query in pages, whose position holds it: paths and positions are in
//! errors, requests and addresses.

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::bounded::unsupported;
use qed_model::ir::{Attribute, Expr, Model};

use crate::{Field, Schema, python};

pub(crate) fn check(s: &Schema) -> Result<(), CartridgeError> {
    for c in &s.collections {
        if let Some(k) = c.key.map(|k| &c.fields[k])
            && k.marked
        {
            return Err(unsupported(
                &k.id,
                "personal data as the key of a document is in its path, which errors and logs hold: use another key, or a generated one",
            ));
        }
    }
    for q in s.queries.iter().filter(|q| q.page.is_some()) {
        let Some((name, _)) = &q.order else { continue };
        let ordered = s.collections[q.target].fields.iter();
        if let Some(f) = ordered.into_iter().find(|f| &f.value.name == name)
            && f.marked
        {
            return Err(unsupported(
                &f.id,
                format!(
                    "the query {} orders its pages by personal data, which the position to go on after would hold: order it by another attribute",
                    q.words
                ),
            ));
        }
    }
    Ok(())
}

/// Whether a dataclass needs `field`.
pub(crate) fn any(s: &Schema) -> bool {
    let parts = s.parts.iter().flat_map(|p| &p.own);
    let own = s.collections.iter().flat_map(|c| &c.fields);
    parts.chain(own).any(|f| f.marked)
}

/// What follows the type of a dataclass's field: its default, and that a
/// marked value is not printed with its object.
pub(crate) fn default(f: &Field) -> String {
    let value = match (&f.initial, f.value.list, f.value.optional) {
        (Some(init), _, _) => Some(init.as_str()),
        (None, true, _) => Some("()"),
        (None, false, true) => Some("None"),
        _ => None,
    };
    match (value, f.marked) {
        (None, false) => String::new(),
        (Some(v), false) => format!(" = {v}"),
        (None, true) => " = _field(repr=False)".into(),
        (Some(v), true) => format!(" = _field(default={v}, repr=False)"),
    }
}

/// The Python literal of an attribute's initial value.
pub(crate) fn initial(model: &Model, a: &Attribute) -> Result<Option<String>, CartridgeError> {
    let Some(e) = &a.initial else {
        return Ok(None);
    };
    let decimals = a.decimals.map(|d| d as u32);
    literal(model, e, decimals)
        .map(Some)
        .ok_or_else(|| unsupported(&a.id, "its initial value is not a literal"))
}

/// The Python literal of a literal of the model.
pub(crate) fn literal(model: &Model, e: &Expr, decimals: Option<u32>) -> Option<String> {
    Some(match e {
        Expr::BoolLit { value } => if *value { "True" } else { "False" }.into(),
        Expr::IntLit { value } => match decimals {
            Some(d) => qed_model::decimals::text(*value, d),
            None => value.to_string(),
        },
        Expr::DecimalLit { value } => value.to_string(),
        Expr::StringLit { value } => python::lit(value),
        Expr::EnumLit { literal } => python::lit(
            &model
                .enums
                .iter()
                .flat_map(|e| &e.literals)
                .find(|l| &l.id == literal)?
                .name,
        ),
        Expr::Unary {
            op: qed_model::ir::UnaryOp::Neg,
            operand,
        } => format!("-{}", literal(model, operand, decimals)?),
        _ => return None,
    })
}
