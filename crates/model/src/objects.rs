//! The instances of a model as values of the types generated from its classes:
//! qed's own catalogues written as models of instances (its commands, the
//! policy of who may change what) are read so.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::instances::Datum;
use crate::ir::{Expr, Model};

/// The instance of that name, as the type generated from its class.
pub fn read<T: DeserializeOwned>(model: &Model, name: &str) -> Result<T, String> {
    serde_json::from_value(object(model, name)?).map_err(|e| format!("{name}: {e}"))
}

/// An instance as the JSON its generated type reads: every attribute of
/// its class by name, the instances it names in full, an attribute not
/// written its initial value, none, or an empty list.
pub fn object(model: &Model, name: &str) -> Result<Value, String> {
    let i = model
        .instances
        .iter()
        .find(|i| i.name == name)
        .ok_or(format!("no instance {name}"))?;
    let class = model
        .classes
        .iter()
        .find(|c| c.id == i.class)
        .ok_or(format!("{name}: no class {}", i.class))?;
    let mut out = Map::new();
    for a in &class.attrs {
        let value = match i.slots.iter().find(|s| s.feature == a.id) {
            Some(s) => datum(model, &s.value)?,
            None if a.multiplicity.upper != Some(1) => json!([]),
            None => match &a.initial {
                Some(Expr::BoolLit { value }) => json!(value),
                Some(Expr::IntLit { value }) => json!(value),
                Some(Expr::StringLit { value }) => json!(value),
                Some(Expr::EnumLit { literal }) => json!(last(literal)),
                _ => Value::Null,
            },
        };
        out.insert(a.name.clone(), value);
    }
    Ok(Value::Object(out))
}

fn last(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or_default()
}

fn datum(model: &Model, d: &Datum) -> Result<Value, String> {
    Ok(match d {
        Datum::IntDatum { value } => json!(value),
        Datum::DecimalDatum { value } | Datum::TextDatum { value } => json!(value),
        Datum::BoolDatum { value } => json!(value),
        Datum::LiteralDatum { literal } => json!(last(literal)),
        Datum::ObjectDatum { instance } => object(model, instance)?,
        Datum::ListDatum { items } => Value::Array(
            items
                .iter()
                .map(|d| datum(model, d))
                .collect::<Result<_, _>>()?,
        ),
    })
}
