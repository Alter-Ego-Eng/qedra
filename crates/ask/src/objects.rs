//! Conditions evaluated on objects: those the model writes, or the model's
//! own elements written as instances of qed's metamodel, by the same
//! evaluator, the gate's.

use qed_model::ir::{
    AttrKind, Attribute, Datum, Expr, Instance, Model, Preference, PrimType, Slot, TypeRef,
};
use qed_model::metamodels;
use serde::Deserialize;
use serde_json::Value;

use crate::references::{Metamodel, id_of, values};
use crate::subject::Subject;
use crate::{Evaluate, Stop};

/// What a preference gives on one instance, as `qed-check --evaluate`
/// writes it.
#[derive(Debug, Clone, Deserialize)]
pub struct Evaluation {
    /// The preference's id.
    pub element: String,
    pub instance: String,
    /// `holds`, `fails`, `not applicable` or `unevaluated`.
    pub result: String,
}

/// A condition as the preference that asks it.
pub(crate) fn asked(id: &str, class: &str, condition: Expr) -> Preference {
    Preference {
        id: id.to_string(),
        name: id.to_string(),
        class: class.to_string(),
        condition,
        weight: 1,
        applies: None,
        conflicts: Vec::new(),
        source: "a question".into(),
        fix: Vec::new(),
        description: None,
    }
}

/// Evaluates conditions on the instances of `model`.
pub(crate) fn evaluate(
    model: &Model,
    conditions: Vec<Preference>,
    run: &Evaluate,
) -> Result<Vec<Evaluation>, Stop> {
    if model.instances.is_empty() || conditions.is_empty() {
        return Ok(Vec::new());
    }
    let mut model = model.clone();
    model.preferences = conditions;
    run(&qed_model::lowering::lower(&model)).map_err(Stop::Failed)
}

/// The model's elements as instances of qed's metamodel, with, for each
/// instance, the element of the text it is in (itself, when it is one).
pub(crate) struct Mirror {
    pub model: Model,
    pub elements: Vec<(String, Option<String>)>,
}

/// Writes the model as instances of its metamodel. The values of secrets
/// are left out: no question reads them.
pub(crate) fn mirror(subject: &Subject) -> Mirror {
    let mut source = subject.all.clone();
    for i in &mut source.instances {
        i.slots
            .retain(|s| subject.sensitive(&s.feature) != Some(&qed_model::ir::Sensitivity::Secret));
    }
    let mut model = metamodels::qed().clone();
    model.instances.clear();
    let mut w = Writer {
        meta: Metamodel::new(),
        subject,
        model: &mut model,
        elements: Vec::new(),
    };
    let json = serde_json::to_value(&source).unwrap_or(Value::Null);
    w.write("Model", &json, &mut Vec::new());
    let elements = w.elements;
    Mirror { model, elements }
}

struct Writer<'a> {
    meta: Metamodel,
    subject: &'a Subject,
    model: &'a mut Model,
    elements: Vec<(String, Option<String>)>,
}

impl Writer<'_> {
    /// Writes an object, and gives the name of its instance.
    fn write(&mut self, class: &str, v: &Value, within: &mut Vec<String>) -> Option<String> {
        let (class, fields) = self.meta.object(class, v)?;
        let id = id_of(class, fields, within).filter(|id| self.subject.located(id));
        if let Some(id) = &id {
            within.insert(0, id.clone());
        }
        let name = format!("Element{}", self.elements.len() + 1);
        self.elements.push((name.clone(), within.first().cloned()));
        let place = self.model.instances.len();
        self.model.instances.push(Instance {
            name: name.clone(),
            class: class.to_string(),
            description: None,
            slots: Vec::new(),
        });
        let mut slots = Vec::new();
        for a in self.meta.attributes(class).to_vec() {
            let many = a.multiplicity.upper != Some(1);
            let mut items: Vec<Datum> = values(fields.get(&a.name))
                .into_iter()
                .filter_map(|x| self.datum(a, x, within))
                .collect();
            let value = if many {
                Datum::ListDatum { items }
            } else if let Some(one) = items.pop() {
                one
            } else {
                continue;
            };
            slots.push(Slot {
                feature: a.id.clone(),
                value,
            });
        }
        self.model.instances[place].slots = slots;
        if id.is_some() {
            within.remove(0);
        }
        Some(name)
    }

    fn datum(&mut self, a: &Attribute, v: &Value, within: &mut Vec<String>) -> Option<Datum> {
        let text = |v: &Value| {
            v.as_str().map(|value| Datum::TextDatum {
                value: value.to_string(),
            })
        };
        if a.kind == AttrKind::Ref {
            return text(v);
        }
        match &a.r#type {
            TypeRef::ClassTypeRef { target } => {
                let instance = self.write(target, v, within)?;
                Some(Datum::ObjectDatum { instance })
            }
            TypeRef::EnumTypeRef { target } => Some(Datum::LiteralDatum {
                literal: format!("{target}.{}", v.as_str()?),
            }),
            TypeRef::PrimTypeRef { prim } => match prim {
                PrimType::Bool => Some(Datum::BoolDatum {
                    value: v.as_bool()?,
                }),
                PrimType::Int => Some(Datum::IntDatum { value: v.as_i64()? }),
                PrimType::Decimal => Some(Datum::DecimalDatum {
                    value: v.as_str()?.to_string(),
                }),
                _ => text(v),
            },
        }
    }
}
