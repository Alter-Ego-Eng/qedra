//! The instances of a model as values of the types generated from its classes:
//! qed's own catalogues written as models of instances (its commands, the
//! policy of who may change what) are read so.

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::instances::Datum;
use crate::ir::{AttrKind, Attribute, Class, Expr, Model};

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

/// An instance as an instance of a metamodel, for a transformation: canonical
/// JSON, in which an object of one of several kinds is under the name of its
/// kind and a reference is the name of the instance it is to. An attribute
/// `id: optional identifier` not written is the name of the instance.
pub fn canonical(model: &Model, name: &str) -> Result<Value, String> {
    part(model, name, &mut Vec::new())
}

fn part<'m>(model: &'m Model, name: &'m str, within: &mut Vec<&'m str>) -> Result<Value, String> {
    if within.contains(&name) {
        return Err(format!("{name} contains itself"));
    }
    let i =
        (model.instances.iter().find(|i| i.name == name)).ok_or(format!("no instance {name}"))?;
    let class = |id: &str| model.classes.iter().find(|c| c.id == id);
    let mut chain: Vec<&Class> = Vec::new();
    let mut next = class(&i.class);
    while let Some(c) = next {
        if chain.iter().any(|o| o.id == c.id) {
            return Err(format!("{} is a kind of itself", c.id));
        }
        chain.push(c);
        next = c.superclass.as_deref().and_then(class);
    }
    within.push(name);
    let mut out = Map::new();
    for a in chain.iter().rev().flat_map(|c| &c.attrs) {
        let written = i.slots.iter().find(|s| s.feature == a.id);
        let value = match (written.map(|s| &s.value), &a.initial) {
            (Some(Datum::ListDatum { items }), _) => Value::Array(
                (items.iter())
                    .map(|d| written_value(model, a, d, within))
                    .collect::<Result<_, _>>()?,
            ),
            (Some(d), _) => written_value(model, a, d, within)?,
            (None, _) if a.multiplicity.upper != Some(1) => json!([]),
            (None, Some(Expr::BoolLit { value })) => json!(value),
            (None, Some(Expr::IntLit { value })) => json!(value),
            (None, Some(Expr::StringLit { value })) => json!(value),
            (None, Some(Expr::EnumLit { literal })) => json!(last(literal)),
            (None, _) if a.name == "id" => json!(name),
            (None, _) => Value::Null,
        };
        out.insert(a.name.clone(), value);
    }
    within.pop();
    let one_of_several = chain.iter().any(|c| c.r#abstract);
    Ok(match one_of_several {
        true => json!({ i.class.as_str(): out }),
        false => Value::Object(out),
    })
}

fn written_value<'m>(
    model: &'m Model,
    a: &Attribute,
    d: &'m Datum,
    within: &mut Vec<&'m str>,
) -> Result<Value, String> {
    match d {
        Datum::ObjectDatum { instance } if a.kind == AttrKind::Ref => Ok(json!(instance)),
        Datum::ObjectDatum { instance } => part(model, instance, within),
        other => datum(model, other),
    }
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
