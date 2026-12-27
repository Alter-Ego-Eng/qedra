//! Whether JSON is an instance of a metamodel (step 50): what a program or
//! a person outside qed gives (settings, data, a change of a file) before
//! a transformation or a printing grammar works on it. The canonical form
//! is the one of qed's own data: an object holds every attribute of its
//! class, `null` for a value that is absent, and an object of an abstract
//! class stands under the name of its kind.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::ir::{AttrKind, Attribute, Class, Expr, Model, PrimType, TypeRef};
use crate::tuml::names::words;

/// How deep the objects of an instance may hold one another.
const DEPTH: usize = 200;

/// A metamodel whose classes are found by name.
#[derive(Debug, Clone)]
pub struct Metamodel<'m> {
    pub model: &'m Model,
    classes: HashMap<&'m str, &'m Class>,
}

impl<'m> Metamodel<'m> {
    pub fn new(model: &'m Model) -> Metamodel<'m> {
        Metamodel {
            model,
            classes: model.classes.iter().map(|c| (c.name.as_str(), c)).collect(),
        }
    }

    pub fn class(&self, name: &str) -> Option<&'m Class> {
        self.classes.get(name).copied()
    }

    /// The class an instance of the metamodel is of: the first declared.
    pub fn root(&self) -> Option<&'m Class> {
        self.model.classes.first()
    }

    /// Whether `class` is `of`, or one of its kinds.
    pub fn is_a(&self, class: &str, of: &str) -> bool {
        let mut c = self.class(class);
        for _ in 0..=self.model.classes.len() {
            match c {
                Some(x) if x.name == of => return true,
                Some(x) => c = x.superclass.as_deref().and_then(|s| self.class(s)),
                None => return false,
            }
        }
        false
    }

    /// The attributes of a class, those of the class it is a kind of first.
    pub fn attributes(&self, class: &'m Class) -> Vec<&'m Attribute> {
        let mut chain = vec![class];
        while let Some(up) = chain
            .last()
            .and_then(|c| c.superclass.as_deref())
            .and_then(|s| self.class(s))
        {
            if chain.len() > self.model.classes.len() {
                break;
            }
            chain.push(up);
        }
        chain.iter().rev().flat_map(|c| &c.attrs).collect()
    }

    pub fn attribute(&self, class: &str, name: &str) -> Option<&'m Attribute> {
        self.attributes(self.class(class)?)
            .into_iter()
            .find(|a| a.name == name)
    }

    /// `v` as an instance of the metamodel's first class, in canonical form;
    /// or where it is none, and why.
    pub fn instance(&self, v: &Value) -> Result<Value, String> {
        let root = self
            .root()
            .ok_or_else(|| format!("{} has no class", self.model.name))?;
        self.object(&root.name, v, &mut Path::default())
            .map_err(|(at, why)| match at.is_empty() {
                true => why,
                false => format!("{at}: {why}"),
            })
    }

    /// `v` as an object of `class`, called `at` in what is said of it.
    pub fn object_at(&self, class: &str, v: &Value, at: &str) -> Result<Value, String> {
        self.object(class, v, &mut Path::default())
            .map_err(|(inner, why)| match inner.is_empty() {
                true => format!("{at}: {why}"),
                false => format!("{at}.{inner}: {why}"),
            })
    }

    /// `v` as the value of the attribute `a`.
    pub fn attribute_value(&self, a: &Attribute, v: &Value) -> Result<Value, String> {
        self.value(a, Some(v), &mut Path::default())
            .map_err(|(at, why)| format!("{at}: {why}"))
    }

    fn object(&self, class: &str, v: &Value, path: &mut Path) -> Result<Value, (String, String)> {
        let Some(c) = self.class(class) else {
            return Err(path.fail(format!("{} has no class {class}", self.model.name)));
        };
        if path.0.len() > DEPTH {
            return Err(path.fail(format!("objects nest more than {DEPTH} deep")));
        }
        if c.r#abstract {
            let (kind, fields) = match v {
                Value::String(kind) => (kind.as_str(), Value::Object(Map::new())),
                Value::Object(o) if o.len() == 1 => {
                    let (k, f) = o.iter().next().expect("one entry");
                    (k.as_str(), f.clone())
                }
                _ => {
                    return Err(path.fail(format!(
                        "an object of a kind of {class} stands under the name of its kind (`{{\"Kind\": {{…}}}}`)"
                    )));
                }
            };
            let of = self
                .class(kind)
                .filter(|k| !k.r#abstract && self.is_a(kind, class));
            if of.is_none() {
                return Err(path.fail(format!("{kind} is no kind of {class}")));
            }
            let made = self.object(kind, &fields, path)?;
            return Ok(match made.as_object().is_some_and(Map::is_empty) {
                // A kind without attributes is written by its name alone.
                true => Value::String(kind.to_string()),
                false => Value::Object(Map::from_iter([(kind.to_string(), made)])),
            });
        }
        let Value::Object(given) = v else {
            return Err(path.fail(format!("expected an object of {class}, found {}", shape(v))));
        };
        let attributes = self.attributes(c);
        if let Some(name) = given
            .keys()
            .find(|k| !attributes.iter().any(|a| a.name == **k))
        {
            let known: Vec<&str> = attributes.iter().map(|a| a.name.as_str()).collect();
            return Err(path.fail(format!(
                "{class} has no attribute `{name}`; it has {}",
                known.join(", ")
            )));
        }
        let mut out = Map::new();
        for a in attributes {
            out.insert(a.name.clone(), self.value(a, given.get(&a.name), path)?);
        }
        Ok(Value::Object(out))
    }

    fn value(
        &self,
        a: &Attribute,
        v: Option<&Value>,
        path: &mut Path,
    ) -> Result<Value, (String, String)> {
        path.0.push(a.name.clone());
        let made = if a.multiplicity.upper == Some(1) {
            match v {
                None | Some(Value::Null) => match initial(a) {
                    Some(value) if v.is_none() => value,
                    _ if a.multiplicity.lower == 0 => Value::Null,
                    // A truth not given is not so.
                    _ if v.is_none() && is_truth(a) => Value::Bool(false),
                    _ => return Err(path.fail(format!("{} is not given", words(&a.name)))),
                },
                Some(v) => self.one(a, v, path)?,
            }
        } else {
            match v {
                None | Some(Value::Null) if a.multiplicity.lower == 0 => Value::Array(Vec::new()),
                Some(Value::Array(items)) => {
                    let mut out = Vec::with_capacity(items.len());
                    for (i, x) in items.iter().enumerate() {
                        path.0.push(i.to_string());
                        out.push(self.one(a, x, path)?);
                        path.0.pop();
                    }
                    let n = i64::try_from(out.len()).unwrap_or(i64::MAX);
                    if n < a.multiplicity.lower || a.multiplicity.upper.is_some_and(|u| n > u) {
                        return Err(path.fail(format!("{n} elements are too few or too many")));
                    }
                    Value::Array(out)
                }
                Some(other) => {
                    return Err(path.fail(format!("expected a list, found {}", shape(other))));
                }
                None => return Err(path.fail(format!("{} is not given", words(&a.name)))),
            }
        };
        path.0.pop();
        Ok(made)
    }

    fn one(&self, a: &Attribute, v: &Value, path: &mut Path) -> Result<Value, (String, String)> {
        let expected = |path: &Path, what: &str| {
            Err(path.fail(format!("expected {what}, found {}", shape(v))))
        };
        match &a.r#type {
            TypeRef::ClassTypeRef { target } if a.kind == AttrKind::Ref => match v {
                Value::String(_) => Ok(v.clone()),
                _ => expected(path, &format!("the identifier of a {target}")),
            },
            TypeRef::ClassTypeRef { target } => self.object(target, v, path),
            TypeRef::EnumTypeRef { target } => {
                let e = self.model.enums.iter().find(|e| e.name == *target);
                let known = e.is_some_and(|e| {
                    v.as_str()
                        .is_some_and(|s| e.literals.iter().any(|l| l.name == s))
                });
                match known {
                    true => Ok(v.clone()),
                    false => expected(
                        path,
                        &format!(
                            "one of {}",
                            e.map(|e| e
                                .literals
                                .iter()
                                .map(|l| l.name.as_str())
                                .collect::<Vec<_>>()
                                .join(", "))
                                .unwrap_or_default()
                        ),
                    ),
                }
            }
            TypeRef::PrimTypeRef { prim } => match (prim, v) {
                (PrimType::Bool, Value::Bool(_)) => Ok(v.clone()),
                (PrimType::Int, Value::Number(n)) if n.is_i64() => {
                    let n = n.as_i64().unwrap_or_default();
                    let within = a.range.as_ref().is_none_or(|r| {
                        let (low, high) = r.whole_bounds();
                        (low..=high).contains(&n)
                    });
                    match within {
                        true => Ok(v.clone()),
                        false => Err(path.fail(format!("{n} is out of its range"))),
                    }
                }
                (PrimType::Bool, _) => expected(path, "true or false"),
                (PrimType::Int, _) => expected(path, "a whole number"),
                (PrimType::Decimal, Value::Number(n)) => Ok(Value::String(n.to_string())),
                (_, Value::String(_)) => Ok(v.clone()),
                _ => expected(path, "a text"),
            },
        }
    }
}

/// Where a value is, from the object asked about.
#[derive(Default)]
struct Path(Vec<String>);

impl Path {
    fn fail(&self, why: String) -> (String, String) {
        (self.0.join("."), why)
    }
}

fn is_truth(a: &Attribute) -> bool {
    matches!(
        a.r#type,
        TypeRef::PrimTypeRef {
            prim: PrimType::Bool
        }
    )
}

fn initial(a: &Attribute) -> Option<Value> {
    Some(match a.initial.as_ref()? {
        Expr::BoolLit { value } => (*value).into(),
        Expr::IntLit { value } => (*value).into(),
        Expr::StringLit { value } => value.clone().into(),
        Expr::EnumLit { literal } => literal.rsplit('.').next()?.into(),
        _ => return None,
    })
}

fn shape(v: &Value) -> String {
    match v {
        Value::Null => "nothing".into(),
        Value::Array(_) => "a list".into(),
        Value::Object(_) => "an object".into(),
        other => {
            let text = other.to_string();
            match text.char_indices().nth(40) {
                Some((at, _)) => format!("{}…", &text[..at]),
                None => text,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn model() -> Model {
        crate::tuml::parse(
            "Model Kits, version 1.\n\nA Kit has:\n  - code: identifier\n  - parts: list of Part\n  - size: optional integer from 0 to 9\n  - open: boolean\n\nA Part is abstract and has:\n  - weight: optional decimal\n\nA Bolt is a kind of Part and has:\n  - kit: reference to Kit\n\nA Nut is a kind of Part.\n",
        )
        .unwrap()
    }

    #[test]
    fn what_is_left_out_is_filled_in_and_what_does_not_fit_is_said_where() {
        let m = model();
        let m = Metamodel::new(&m);
        assert_eq!(
            m.instance(&json!({"code": "k", "parts": [{"Bolt": {"kit": "k", "weight": 1.5}}]}))
                .unwrap(),
            json!({"code": "k", "open": false, "size": null, "parts": [{"Bolt": {"kit": "k", "weight": "1.5"}}]})
        );
        let refused = |v: Value, said: &str| {
            let e = m.instance(&v).unwrap_err();
            assert_eq!(e, said);
        };
        refused(json!({}), "code: code is not given");
        refused(
            json!({"code": "k", "size": 12}),
            "size: 12 is out of its range",
        );
        refused(
            json!({"code": "k", "parts": [{"Kit": {}}]}),
            "parts.0: Kit is no kind of Part",
        );
        refused(
            json!({"code": "k", "colour": 1}),
            "Kit has no attribute `colour`; it has code, parts, size, open",
        );
    }
}
