//! Where a model names its elements: a query over the model as an instance
//! of qed's metamodel (`model/self/qed.tuml`). The metamodel says which
//! attributes are references (`source: reference to State`), so every use
//! of every element is found by it, in rules, conditions, effects, types and
//! rights alike, and a new reference of the metamodel is followed without a
//! change here. Written by hand because qed's transformations name the
//! attributes they read; none ranges over the attributes of a metamodel.

use std::collections::{BTreeMap, BTreeSet};

use qed_model::ir::{AttrKind, Attribute, Class, Model, TypeRef};
use qed_model::metamodels;
use serde_json::Value;

use crate::subject::{Subject, lineage};

/// Attributes of the metamodel that name elements by texts, not references.
const NAMED_BY_TEXT: &[(&str, &str)] = &[
    ("Requirement", "satisfiedBy"),
    ("Slot", "feature"),
    ("ObjectDatum", "instance"),
];

/// One place where the model names an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reference {
    /// The element named.
    pub to: String,
    /// The class of the metamodel that names it, and its attribute.
    pub class: String,
    pub feature: String,
    /// The elements around the place that the text writes, the nearest
    /// first (`Pump.Therapy[…]`, `Pump.Therapy`, `Pump`).
    pub within: Vec<String>,
}

/// The classes of the metamodel by name, with their attributes, their
/// superclasses' first.
pub(crate) struct Metamodel {
    classes: BTreeMap<&'static str, (&'static Class, Vec<&'static Attribute>)>,
}

impl Metamodel {
    pub(crate) fn new() -> Self {
        let m: &'static Model = metamodels::qed();
        Metamodel {
            classes: m
                .classes
                .iter()
                .map(|c| {
                    let mut up = lineage(m, &c.id);
                    up.reverse();
                    let attrs = up.into_iter().flat_map(|k| &k.attrs).collect();
                    (c.name.as_str(), (c, attrs))
                })
                .collect(),
        }
    }

    pub(crate) fn attributes(&self, class: &str) -> &[&'static Attribute] {
        self.classes.get(class).map_or(&[], |c| &c.1)
    }

    /// The class an object is of, and its fields: an object of an abstract
    /// class is tagged with its kind.
    pub(crate) fn object<'v>(
        &self,
        class: &str,
        v: &'v Value,
    ) -> Option<(&'static str, &'v Value)> {
        let (name, (c, _)) = self.classes.get_key_value(class)?;
        if !c.r#abstract {
            return Some((*name, v));
        }
        let (tag, fields) = match v {
            Value::String(tag) => (tag.as_str(), &Value::Null),
            Value::Object(o) => {
                let (tag, fields) = o.iter().next()?;
                (tag.as_str(), fields)
            }
            _ => return None,
        };
        self.classes.get_key_value(tag).map(|(k, _)| (*k, fields))
    }
}

/// The values of an attribute, one or a list.
pub(crate) fn values(v: Option<&Value>) -> Vec<&Value> {
    match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items.iter().collect(),
        Some(v) => vec![v],
    }
}

/// The id the text writes an object by, if it does.
pub(crate) fn id_of(class: &str, fields: &Value, within: &[String]) -> Option<String> {
    let text = |k: &str| fields.get(k).and_then(Value::as_str);
    match class {
        "Instance" => text("name").map(str::to_string),
        "Slot" => Some(format!(
            "{}.{}",
            within.first()?,
            text("feature")?.rsplit('.').next()?
        )),
        _ => text("id").map(str::to_string),
    }
}

/// The id of what a state does when it is entered or left, an attribute of
/// the state (`Pump.Therapy[entering Running]`).
pub(crate) fn action_id(attribute: &str, state: &str) -> String {
    let (machine, name) = state.rsplit_once('.').unwrap_or(("", state));
    let words = qed_model::tuml::syntax::action_words(attribute == "exit", name);
    format!("{machine}[{words}]")
}

/// Every reference of the model, in the order it is written.
pub(crate) fn references(subject: &Subject) -> Vec<Reference> {
    let model = serde_json::to_value(&subject.all).unwrap_or(Value::Null);
    let mut out = Vec::new();
    collect(
        &Metamodel::new(),
        "Model",
        &model,
        &|id| subject.located(id),
        &mut Vec::new(),
        &mut out,
    );
    out
}

/// Every place where a model names an element, for one that asks of a model
/// without its text: what is named, the attribute of the metamodel that
/// names it, and the elements around the place, the nearest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming {
    pub to: String,
    pub feature: String,
    pub within: Vec<String>,
}

/// The namings of a model, in the order of the metamodel.
pub fn namings(model: &Model) -> Vec<Naming> {
    let value = serde_json::to_value(model).unwrap_or(Value::Null);
    let mut out = Vec::new();
    let (meta, all) = (Metamodel::new(), |_: &str| true);
    collect(&meta, "Model", &value, &all, &mut Vec::new(), &mut out);
    out.into_iter()
        .map(|r| Naming {
            to: r.to,
            feature: r.feature,
            within: r.within,
        })
        .collect()
}

/// The references of one object of the metamodel, such as a condition.
pub(crate) fn references_of(class: &str, object: &Value) -> Vec<Reference> {
    let mut out = Vec::new();
    collect(
        &Metamodel::new(),
        class,
        object,
        &|_| false,
        &mut Vec::new(),
        &mut out,
    );
    out
}

fn collect(
    meta: &Metamodel,
    class: &str,
    v: &Value,
    located: &dyn Fn(&str) -> bool,
    within: &mut Vec<String>,
    out: &mut Vec<Reference>,
) {
    let Some((class, fields)) = meta.object(class, v) else {
        return;
    };
    let id = id_of(class, fields, within).filter(|id| located(id));
    if let Some(id) = &id {
        within.insert(0, id.clone());
    }
    for a in meta.attributes(class) {
        let here = values(fields.get(&a.name));
        if a.kind == AttrKind::Ref || NAMED_BY_TEXT.contains(&(class, a.name.as_str())) {
            out.extend(here.iter().filter_map(|x| {
                Some(Reference {
                    to: x.as_str()?.to_string(),
                    class: class.to_string(),
                    feature: a.name.clone(),
                    within: within.clone(),
                })
            }));
        } else if let TypeRef::ClassTypeRef { target } = &a.r#type {
            for x in here {
                let action = (target == "StateAction")
                    .then(|| fields.get("id").and_then(Value::as_str))
                    .flatten()
                    .map(|state| action_id(&a.name, state))
                    .filter(|id| located(id));
                let inside = action.is_some();
                if let Some(id) = action {
                    within.insert(0, id);
                }
                collect(meta, target, x, located, within, out);
                if inside {
                    within.remove(0);
                }
            }
        }
    }
    if id.is_some() {
        within.remove(0);
    }
}

/// The elements that read `element`, each with the derived value or the
/// operation it reads it through, if it does not itself: what names it, and
/// what names a derived value or an operation that does, and so on.
pub(crate) fn readers(
    subject: &Subject,
    all: &[Reference],
    element: &str,
) -> Vec<(Reference, Option<String>)> {
    let computed: BTreeSet<&str> = subject
        .all
        .classes
        .iter()
        .flat_map(|c| c.derived.iter().map(|d| d.id.as_str()))
        .chain(subject.all.operations.iter().map(|o| o.id.as_str()))
        .collect();
    let mut seen = BTreeSet::from([element.to_string()]);
    let mut todo = std::collections::VecDeque::from([element.to_string()]);
    let mut out = Vec::new();
    while let Some(e) = todo.pop_front() {
        for r in all.iter().filter(|r| r.to == e) {
            let via = (e != element).then(|| e.clone());
            if let Some(d) = r.within.iter().find(|w| computed.contains(w.as_str()))
                && seen.insert(d.clone())
            {
                todo.push_back(d.clone());
            }
            out.push((r.clone(), via));
        }
    }
    out
}

/// The attributes and ends a condition reads, itself or through derived
/// values and operations.
pub(crate) fn read_by(subject: &Subject, condition: &qed_model::ir::Expr) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut todo = vec![serde_json::to_value(condition).unwrap_or(Value::Null)];
    while let Some(v) = todo.pop() {
        for r in references_of("Expr", &v) {
            if out.contains(&r.to) {
                continue;
            }
            for d in subject.all.classes.iter().flat_map(|c| &c.derived) {
                if d.id == r.to {
                    todo.extend(serde_json::to_value(&d.value));
                }
            }
            for o in subject.all.operations.iter().filter(|o| o.id == r.to) {
                for c in &o.cases {
                    todo.extend(
                        c.condition
                            .iter()
                            .chain(&c.result)
                            .flat_map(serde_json::to_value),
                    );
                }
            }
            out.push(r.to);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The metamodel names elements by texts in these places only: any other
    /// text holding an id would be missed.
    #[test]
    fn what_names_elements_by_text_is_in_the_metamodel() {
        let m = Metamodel::new();
        for (class, attribute) in NAMED_BY_TEXT {
            assert!(
                m.attributes(class).iter().any(|a| a.name == *attribute),
                "{class}.{attribute}"
            );
        }
        let references = m
            .classes
            .values()
            .flat_map(|c| &c.1)
            .filter(|a| a.kind == AttrKind::Ref)
            .count();
        assert!(references > 50, "{references} references");
    }
}
