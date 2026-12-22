//! Instances (step 38a): `The House Home has:` and the values written.

use super::*;
use crate::ir::{Datum, Instance};

/// An instance: its values one per line, in the order of the IR; several
/// values separated by commas and `and`.
pub(super) fn instance_block(i: &Instance, detail: Detail) -> Result<String> {
    let class = last_segment(&i.class);
    if i.slots.is_empty() {
        let mut s = format!("The {class} {}.\n", i.name);
        desc(&mut s, &i.description, "", detail);
        return Ok(s);
    }
    let mut s = format!("The {class} {} has:\n", i.name);
    desc(&mut s, &i.description, "", detail);
    for slot in &i.slots {
        s.push_str(&format!("  - {}\n", slot_text(i, slot)?));
    }
    Ok(s)
}

/// One value of an instance as written: `plot area: 300`, `rooms: Galley
/// and Den`.
pub(super) fn slot_text(i: &Instance, slot: &crate::ir::Slot) -> Result<String> {
    let items = match &slot.value {
        Datum::ListDatum { items } => items.iter().collect(),
        d => vec![d],
    };
    let mut texts = Vec::new();
    for d in items {
        texts.push(datum(&i.name, d)?);
    }
    let joined = match texts.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => texts.join(""),
    };
    Ok(format!("{}: {joined}", words(last_segment(&slot.feature))))
}

/// One value, spelled as the same literal in a condition.
fn datum(element: &str, d: &Datum) -> Result<String> {
    let e = match d {
        Datum::IntDatum { value } => Expr::IntLit { value: *value },
        Datum::DecimalDatum { value } => Expr::DecimalLit {
            value: value.clone(),
        },
        Datum::TextDatum { value } => Expr::StringLit {
            value: value.clone(),
        },
        Datum::BoolDatum { value } => Expr::BoolLit { value: *value },
        Datum::LiteralDatum { literal } => Expr::EnumLit {
            literal: literal.clone(),
        },
        Datum::ObjectDatum { instance } => return Ok(instance.clone()),
        Datum::ListDatum { .. } => return err(element, "a list inside a list cannot be written"),
    };
    value(element, &e, 0)
}
