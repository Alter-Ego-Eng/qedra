//! How much a model grows when its derived values and its calls of library
//! operations are written out ([`crate::lowering`]), computed without doing
//! it. A few lines can ask for more memory than any machine has (each
//! derived value twice the one before it), so a model from outside is
//! measured first (step 60a).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::ir::Model;

/// The size and the depth of a model written out, in parts of its JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Growth {
    /// Parts added to those the model has as it is written.
    pub added: u64,
    /// How deep its deepest value is.
    pub depth: u64,
}

/// A value once written out: its own parts, and how often and how deep it
/// holds each parameter of the operation it is in.
#[derive(Debug, Clone, Default)]
struct Form {
    size: u64,
    depth: u64,
    params: BTreeMap<String, (u64, u64)>,
}

impl Form {
    /// Add a part of this value, `below` levels under it.
    fn take(&mut self, part: Form, below: u64, times: u64) {
        self.size = self.size.saturating_add(part.size.saturating_mul(times));
        self.depth = self.depth.max(part.depth.saturating_add(below));
        for (name, (count, depth)) in part.params {
            let p = self.params.entry(name).or_default();
            p.0 = p.0.saturating_add(count.saturating_mul(times));
            p.1 = p.1.max(depth.saturating_add(below));
        }
    }
}

#[derive(Default)]
struct Forms {
    derived: BTreeMap<String, Form>,
    /// The parameters and the body of each operation that is written out.
    operations: BTreeMap<String, (Vec<String>, Form)>,
}

impl Forms {
    fn of(&self, v: &Value) -> Form {
        let mut out = Form {
            size: 1,
            depth: 1,
            ..Form::default()
        };
        match v {
            Value::Object(map) => {
                if map.len() == 1
                    && let Some((tag, inner)) = map.iter().next()
                    && let Some(form) = self.written_out(tag, inner)
                {
                    return form;
                }
                for part in map.values() {
                    out.take(self.of(part), 1, 1);
                }
            }
            Value::Array(items) => {
                for part in items {
                    out.take(self.of(part), 1, 1);
                }
            }
            _ => {}
        }
        out
    }

    /// What replaces a use of a derived value, a call or a parameter.
    fn written_out(&self, tag: &str, inner: &Value) -> Option<Form> {
        match tag {
            "DerivedRef" => self.derived.get(inner["derived"].as_str()?).cloned(),
            "ParamRef" => Some(Form {
                size: 0,
                depth: 0,
                params: BTreeMap::from([(inner["name"].as_str()?.to_string(), (1, 1))]),
            }),
            "Invoke" => {
                let (names, body) = self.operations.get(inner["operation"].as_str()?)?;
                let args = inner["args"].as_array()?;
                let mut out = Form {
                    size: body.size,
                    depth: body.depth,
                    ..Form::default()
                };
                for (name, arg) in names.iter().zip(args) {
                    if let Some((count, depth)) = body.params.get(name) {
                        out.take(self.of(arg), *depth, *count);
                    }
                }
                Some(out)
            }
            _ => None,
        }
    }
}

/// How much the model grows; `None` when it has nothing to write out.
pub fn growth(model: &Model) -> Option<Growth> {
    let derived = model.classes.iter().any(|c| !c.derived.is_empty());
    let bodies = model.operations.iter().any(|o| !o.cases.is_empty());
    if !derived && !bodies {
        return None;
    }
    let json = |v: serde_json::Result<Value>| v.expect("the IR serializes");
    let mut forms = Forms::default();
    // Each uses only those before it.
    for o in &model.operations {
        if o.refuses || o.cases.is_empty() || o.measure.is_some() {
            continue;
        }
        let body = forms.of(&json(serde_json::to_value(&o.cases)));
        let names = o.params.iter().map(|p| p.name.clone()).collect();
        forms.operations.insert(o.id.clone(), (names, body));
    }
    for d in model.classes.iter().flat_map(|c| &c.derived) {
        let form = forms.of(&json(serde_json::to_value(&d.value)));
        forms.derived.insert(d.id.clone(), form);
    }
    let whole = json(serde_json::to_value(model));
    let before = Forms::default().of(&whole);
    let after = forms.of(&whole);
    Some(Growth {
        added: after.size.saturating_sub(before.size),
        depth: after.depth,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doubling(n: usize) -> Model {
        let mut text = String::from(
            "Model M, version 1.\n\nA Box has:\n  - x: integer from 0 to 1, initially 0\n",
        );
        let mut before = "x".to_string();
        for i in 0..n {
            let name = format!("y{}", (b'a' + i as u8) as char);
            text += &format!("\nThe {name} of a Box is the {before} times the {before}.\n");
            before = name;
        }
        crate::tuml::parse(&text).unwrap()
    }

    #[test]
    fn growth_is_what_writing_out_adds() {
        let parts = |m: &Model| Forms::default().of(&serde_json::to_value(m).unwrap());
        for n in 1..8 {
            let m = doubling(n);
            let g = growth(&m).unwrap();
            let out = parts(&crate::derived::expand(&m));
            assert_eq!(g.added, out.size - parts(&m).size, "{n}");
            assert_eq!(g.depth, out.depth, "{n}");
        }
    }

    #[test]
    fn growth_is_measured_where_writing_out_would_not_end() {
        assert!(growth(&doubling(26)).unwrap().added > 1 << 26);
        assert_eq!(
            growth(&crate::tuml::parse("Model M, version 1.\n").unwrap()),
            None
        );
    }

    #[test]
    fn the_models_of_the_repository_grow_little() {
        for file in [
            "domain/pump",
            "domain/shop",
            "domain/probe",
            "fixtures/dial",
            "fixtures/walk",
        ] {
            let path = format!("{}/../../model/{file}.tuml", env!("CARGO_MANIFEST_DIR"));
            let m = crate::tuml::workspace::parse_file(path.as_ref()).unwrap();
            let g = growth(&m).unwrap_or(Growth { added: 0, depth: 0 });
            assert!(g.added < 100_000 && g.depth < 100, "{file}: {g:?}");
        }
    }
}
