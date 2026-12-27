//! Structural diff of two models, element by element (keyed by IR
//! identifier), in the words of the language.

use std::collections::BTreeMap;

use qed_model::ir::Model;
use qed_model::tuml::{self, Element, ElementKind, PrintError};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
}

impl ChangeKind {
    pub fn words(self) -> &'static str {
        match self {
            ChangeKind::Added => "added",
            ChangeKind::Removed => "removed",
            ChangeKind::Changed => "changed",
        }
    }
}

/// One changed element: before, after, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub before: Option<Element>,
    pub after: Option<Element>,
}

impl Change {
    /// The element as it is after the change, or before if it was removed.
    pub fn element(&self) -> &Element {
        self.after
            .as_ref()
            .or(self.before.as_ref())
            .expect("a change has an element")
    }

    pub fn to_json(&self) -> Value {
        let e = self.element();
        let side = |x: &Option<Element>| {
            x.as_ref().map_or(
                Value::Null,
                |x| json!({"text": x.text, "description": x.description}),
            )
        };
        json!({
            "change": self.kind.words(),
            "kind": e.kind.words(),
            "id": e.id,
            "owner": e.owner,
            "before": side(&self.before),
            "after": side(&self.after),
        })
    }
}

/// Changes from `old` to `new`: added and changed elements in the order of
/// `new`, then removed elements in the order of `old`.
pub fn diff(old: &Model, new: &Model) -> Result<Vec<Change>, PrintError> {
    Ok(between(&tuml::elements(old)?, &tuml::elements(new)?))
}

/// [`diff`] of the elements of two models.
pub(crate) fn between(old_elements: &[Element], new_elements: &[Element]) -> Vec<Change> {
    // The model element is keyed by kind, so a renamed model is a change.
    let key = |e: &Element| {
        if e.kind == ElementKind::Model {
            String::new()
        } else {
            e.id.clone()
        }
    };
    let before: BTreeMap<String, &Element> = old_elements.iter().map(|e| (key(e), e)).collect();
    let after: BTreeMap<String, &Element> = new_elements.iter().map(|e| (key(e), e)).collect();
    let mut out = Vec::new();
    for e in new_elements {
        match before.get(&key(e)) {
            None => out.push(Change {
                kind: ChangeKind::Added,
                before: None,
                after: Some(e.clone()),
            }),
            Some(b) if *b != e => out.push(Change {
                kind: ChangeKind::Changed,
                before: Some((*b).clone()),
                after: Some(e.clone()),
            }),
            Some(_) => {}
        }
    }
    for e in old_elements {
        if !after.contains_key(&key(e)) {
            out.push(Change {
                kind: ChangeKind::Removed,
                before: Some(e.clone()),
                after: None,
            });
        }
    }
    out
}
